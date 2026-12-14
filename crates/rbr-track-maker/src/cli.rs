//! Command dispatch of the `rbr-track-maker` executable.
use crate::build::{self, Input, Options};
use crate::{
    barriers, bridge, buildings, dem::Dem, ditch, geo, lidar, ortho, osm, osmroads, paved, pavement, poles, profile,
    props, route, signfaces::SignFaces, tracks, trees, treeset, understorey, yards,
};
use rbr_btb_writer::{control::Control, road::Line};
use std::path::{Path, PathBuf};
use std::sync::{atomic::AtomicBool, Arc};

/// `eprintln!` with the elapsed time in front (`timing`).
macro_rules! say {
    ($($arg:tt)*) => { crate::timing::say(&format!($($arg)*)) };
}

const HELP: &str = "rbr-track-maker: real-world stages as BTB stages for ReRBR (experimental)

Usage:
  rbr-track-maker build --route ROUTE.geojson --from KM --to KM --cache DIR [--name NAME] [--out DIR] [--replace] [--no-fit]
         [--width M] [--smooth M] [--zoom Z] [--vista M] [--terrain URL] [--ortho on|off] [--ground-detail DIR] [--paved-width lidar|off] [--near-res M] [--title TITLE]
         [--road-source lidar|picc [--road-line paved|fit]]
         [--trees FILE.json --tree-models DIR [--hedge-sections DIR] [--tree-set FILE] [--near-detail] [--far-trees] [--bank-props] [--tree-scatter]] [--poles FILE.json] [--road-texture DIR [--road-look FILE.json]] [--gutters FILE.json] [--buildings osm|osm+lidar --lidar DIR [--building-reach M] [--building-detail]] [--barriers osm|osm+picc [--picc DIR]] [--props osm|FILE.json] [--edits FILE.json|DIR ... [--props-index FILE.json] [--sign-faces DIR]] [--guardrails FILE.json] [--fences FILE.json] [--osm-roads guide|paved|sideroads|off] [--yards osm|off] [--understorey on|off] [--verge-grass on|off] [--rally-people mesh|figures]

build writes the stretch FROM..TO km of the route (a GeoJSON LineString in WGS84, the first in the file) as a BTB
stage: the road on the terrain, flat coloured, with its driveline, timing and pacenotes. The stage keeps 50 m before
FROM and 40 m after TO, or --margin M metres at both ends (as far as the route goes; `trees` and `poles` take it too, to
cover them). The terrain is Mapterhorn's (Wallonia: SPW MNT 2021-2022, CC BY 4.0), read by byte range from
--terrain (default the archive that covers eastern Belgium) at zoom Z (default 17) and kept in DIR/dem. The frame is
Belgian Lambert 2008 (EPSG:3812). The route's repeated points and reversals are dropped and its plan smoothed over
--smooth M (a Gaussian's sigma, default 2 m), every metre. The line is then moved onto the road the terrain shows (the
flat bench across it) with the bench's width (`profile`), unless --no-fit; --width is the width where none is found
(default 4.5 m). A dip in the road under 30 m long and over 2 m deep (a bridge the bare-earth terrain lacks) is
raised to a straight deck (`bridge`); with --lidar DIR (SPW's .laz tiles) the deck takes the point cloud's class 10 extent,
height and width, and is drawn as a slab over the open valley with parapets (the collision stays the raised deck, with the
parapets). Beyond the 150 m of ground a draw-only vista runs out to --vista M from the line
(default 10000, 0 for none; the renderer draws to 10 km), from the terrain at zoom 13: 16-32 m cells to 3 km, coarser
beyond, all fallen by the earth's curve. The ground is coloured from SPW's 2023 summer orthophotos
(CC BY 4.0; 0.5 m per pixel near, 4 m in the vista, 16 m past 3 km, fetched and kept in DIR/ortho) unless --ortho off, which leaves it
flat green. --trees FILE.json (the output of `trees`) draws those trees as crossed cards of CC0 Poly Haven models
(fir_tree_01 a, b, c for conifers, tree_small_02 for broadleaves) read from --tree-models DIR (`DIR/<model>/<model>_1k.gltf`
with its textures and `*_alpha_1k.png` cut-outs; required with --trees, no default). Each tree stands on the stage's
ground at the LiDAR height; the models are baked once and kept in DIR/trees of --cache. Output defaults to the player's tracks
folder. --hedge-sections DIR (with --trees, DIR/hedges.json: the generated hedge sections) lays the hedges (chains of shrubs a metre apart) as rows of 3-5 m sections along their lines instead of shrub points (opt-in). --tree-set FILE (with --trees and --tree-models DIR) draws the trees and shrubs from a JSON manifest of role -> models (each `{\"path\": FOLDER, ...}` a glTF folder under the manifest's `asset_dir`, else --tree-models DIR): the roles it names (conifer, larch, broadleaf, bare, half, poplar trees; shrub, bracken, hedge, neat, fern, bramble, scrub shrubs) replace the Poly Haven lists for those roles, every other role keeping the current models; without it the build is unchanged. --near-detail (with --trees) draws the near tree models with the source's bark texture and denser shaded foliage quads instead of the flat-colour trunk and sparse quads (opt-in; without it the build is unchanged). --near-mesh (with --trees) draws the near tree models as the source's own decimated geometry (trunk and branches with bark, leaf cards with their cut-outs, about 20 k triangles a prototype) instead of voxel quads (opt-in; without it the build is unchanged; with both flags the mesh wins). --far-trees (with --trees, --vista and the ortho; opt-in, drawn only) scatters crossed-card trees of the existing models over the woods the vista and far ring photos show, and rows of trees along thin dark lines between fields, beyond the LiDAR trees, out to 6 km (`fartrees`: three bands of larger and sparser trees, one atlas, one object per tile); collision, driveline and pacenotes are unchanged. --tree-scatter (with --trees and --tree-set; opt-in, drawn only) adds a mid layer of shrubs and young trees (2-8 m, 3.5+ m off the paved edge, not on ground over 30 deg) under the yellow and green stands of the woods (`stands::understorey`); --bank-props (with --trees; opt-in, drawn only) lays roots, stones, fallen branches and logs on and at the foot of the roadside banks under the woods' crowns (`bankprops`: stones, branches and logs are the props library's models when it holds them, roots are generated; nothing collides). --road-texture DIR draws the road with the asphalt photo (`*diff*.jpg`) in DIR (CC0 Poly Haven asphalt_02), tinted to the
ortho's median road colour x0.65 (damp), its edges ragged and fading into the verge; without it the road is a flat grey. --road-look FILE (JSON by route metres: `tint`, `sections` with `gain` and `litter`, `markings` of kind edge or centre; see look.rs) makes the road a long texture (40 m before it repeats) with wheel tracks, tar patches, joints and leaf litter, a light gain per section, and paint over the marked stretches (drawn only). Its damp detail (`mouths` dirt aprons at the side-road and track mouths, `damp` dark patches, `surface` wheel-track/leaf/grain tuning, `finish` normal map and dry sheen) is drawn texture and material only. --gutters FILE (JSON `gutters`: `from`, `to` route metres, `side` left or right, `width`; see gutters.rs) draws concrete gutters over the outer `width` of the paved surface (the asphalt ends at their inner edge, the paved edge stays), flush with it, road surface in the collision, no verge paint there.
--paved-width lidar (the default with --lidar; off for the bench's width) draws the road and sets its collision's road surface over the paved strip the
LiDAR's ground returns show (darker in intensity than the verge): its width and middle, smoothed along the road, at least
2.4 m and reaching 1 m either side of the driveline; the terrain fit, the band and the driveline stay. --paved-dump FILE
writes the strips' edges (CSV) for overlays. --ground-detail DIR (CC0 Poly Haven `grass_ground` and `rock_ground_02` in DIR) tiles their detail over the near ground's picture, rock on steep faces; --woods-detail DIR (CC0 Poly Haven `forest_leaves_02` and `rock_face_04` in DIR, with --ground-detail) adds leaf litter on the woods' ground and banks and a rock face texture on --rock faces; --surf-ground DIR (with --ground-detail) and --surf-woods DIR (with --woods-detail) swap those packs' November photo materials in slot by slot (mud-grass, rubble and mossy stone, slate, render, timber, gravel; dense litter, schist), rendered houses and boarded sheds on a second material, the means kept; without them the build is unchanged; --near-res M sets the near picture's metres per pixel (default 0.5, the ortho's own is 0.25). --out DIR writes DIR/<name> (default TM_<route file stem>). --buildings osm (needs --lidar DIR) draws OpenStreetMap's buildings (Overpass, ODbL, kept in DIR/osm of --cache) within --building-reach M (default 200) of the line as walls and a flat or gabled roof, their heights and roof forms from the LiDAR's class 1 returns, their roof colour from the ortho, in a palette texture; those within 30 m of the road collide; trees inside a footprint are dropped. `osm+lidar` adds rectangles for class 1 clusters OSM lacks. --building-detail draws facades by style (schist, brick, render, slate-hung walls, barns with arched doors, dormers, shutters, verge trim) picked from the OSM tag, size, roof and roof colour; without it the build is unchanged. --barriers osm draws OSM walls, retaining and city walls, fences and guard rails within 120 m of the line (one Overpass query per 1 km square, kept as DIR/osm/barriers_*.json), drops the shrubs standing on a wall or fence (a wall without a tagged height takes the median of theirs) and fills shrubs along OSM hedges; walls and guard rails within 15 m of the road collide; `osm+picc` (with --picc DIR, scripts/picc-fetch.py's layers, SPW, CC BY 4.0) adds the PICC survey's fences and walls that OSM does not map, on their surveyed lines within 30 m of the line (drawn only; the shrubs on them stay), and stands its hedge lines as even rows of shrubs, as high as the shrubs the LiDAR has about each line (those are taken up). --props osm|FILE.json draws OSM's roadside nodes (village boards, give way, stop, benches, waste baskets, post boxes, bollards; Overpass, kept as DIR/osm/furniture_*.json) as signs and furniture, lamp heads on the --poles poles among 4+ buildings and, from the file's chevrons list (objects with s, the route distance in m, and turn, left or right), red and white chevron boards on the outside of those bends, and from its signs, markers, lamps and logs lists warning, regulatory and direction signs, white marker posts, lamp posts and log stacks at route distances; all 1 m or more off the paved strip, posts and boxes within 15 m of the road collide. With the props index open (see --edits), listed log stacks and marker posts become the fit library models and the listed rails and wooden poles their Sketchfab textures; --sign-faces DIR textures the plates with Belgian faces (its `code`, else flat). --edits FILE.json applies a hand-edits file (`rbr_stage_edits`, written by the viewer's edit mode): its props are placed exactly at their map position (e, n; yaw = the compass heading the front faces, degrees clockwise from north), settled on the ground, with no move off the paved strip (a warning line for each within 0.5 m of it) and the collision of the same kind of generated prop; its library model props (kind `model`, an id of the props index: --props-index FILE, else `$RBR_PROPS_INDEX`, else `props-index.json` beside --tree-models DIR) are drawn the same way, a box collider within 15 m of the driveline, except the ids under `rally/` (`crowd_N`, `marshal[_yellow][_pair]`, `photographer`, `arrow_left|right|straight[_orange]`, `caution[_orange]`, `anticut_board`, `anticut_post`, `anticut_beacon`, `water_barrier_red|white`, `bale_square`), which are drawn in code without the index (people, boards and posts never collide; with --rally-people figures, default mesh, marshals, photographers and crowds of up to 5 go to the stage's crowd.json for the renderer's figures instead of being drawn), and its `rally_tape` and `net` fences go to the stage's track-1_M.fnc for the renderer's cloth fences; its removal discs drop the generated trees, shrubs (LiDAR, understorey, hedge fill), verge grass strips and tufts, and props (OSM furniture, chevrons, listed signs, lamps, logs, bales, pole lamp heads) whose centre lies inside. Without it the stage is unchanged. --guardrails FILE.json draws guard rails (W-beam on posts, yellow where marked) from a hand list `{\"guardrails\":[{\"from\":ROUTE_M,\"to\":ROUTE_M,\"side\":\"left|right\",\"yellow\":true}]}` read off the video, 1.2 m outside the paved strip, colliding within 15 m of the road. --fences FILE.json draws pasture fences (posts every 3.5 m, 1.2 m high, three wires) from a hand list `{\"fences\":[{\"from\":ROUTE_M,\"to\":ROUTE_M,\"side\":\"left|right\",\"posts\":\"wood|concrete\"}]}` read off the video, 1.2 m outside the paved strip, none within 6 m of a side road's stub; posts within 15 m of the road collide, wires never. --osm-roads guide (default off; `paved` does only the strips' part, `sideroads` only the stubs; kept as DIR/osm/highways_*.json) uses OSM's highway ways as a guide: a LiDAR paved strip whose middle lies over 2.5 m from the mapped way is dropped, a station without one takes the way's centre line, the paved edge is held across side-road mouths, and short stubs (45 m) of the drivable side roads at junctions are drawn as road ribbons with the road surface in the collision (width from the OSM tag, the LiDAR strips or the class); the fitted line is never moved. --yards osm (default off) gives the collision under OSM's `highway=track` (dirt, 133) and `service` ways (gravel, 17; the `surface` tag decides, paved ones none), and under farmyards and areas tagged with an unpaved surface (gravel or as tagged; Overpass, kept as DIR/osm/yards_*.json), within 40 m of the road, a loose surface id by each ground triangle's centroid; no geometry is added. --understorey off drops the understorey shrubs seeded under the woods' crowns (on by default with --trees; `understorey`). --verge-cut off (default on with --lidar) leaves the verge as the terrain gives it, not cut to the LiDAR's ground returns (ditches, the drop at the paved edge; collision cells split to 0.5 m where it bends). --road-edge off keeps the verge as the terrain gives it: on (the default) the asphalt's edge is raised (a chamfer 8-24 cm wide dropping 3-10 cm to the verge, the LiDAR's drop where it is found, 6.5 cm elsewhere, not twice where a ditch or gutter already falls; none at side roads or bridges; `pavement`). --road-rough IRI|off sets the asphalt's unevenness (swells of 1.6-13 m, the same each build at a map point) to that International Roughness Index in m/km (default 1.0; off: smooth; edge and roughness both off give the build without them, byte for byte). --lod-reach F (1 to 3, default 1: unchanged) multiplies the distances at which things change their drawing: the trees' mesh bands (--near-mesh) or model range, the shrubs' mesh range, the verge tufts' and strips' reach (the renderer draws each 1.5 times further still). --verge-grass off drops the verge grass (on by default; `tufts` keeps the tufts, denser, without the strips): three staggered rows of long strips of blades 0.8-2.6 m outside the paved edge (2 triangles each, to 100 m) and tufts of long grass, dead stalks and weeds (`grass`, 4 triangles each, to 80 m), denser by hedges, fences and shrubs, sparse and short among buildings, none on yards, drives, side-road stubs, buildings, walls and gutters. --air-saturation F scales the post pass's saturation for this stage only (`[ReRbrAir]` of settings.ini; 1 neutral), --air-exposure F its exposure, --air-sun-tint \"R, G, B\" tints the sun's direct light at unit luminance, --air-grade FILE.png grades the finished frame through a 32 x 256 RGBA look-up table (x green, y blue * 16 + red), --air-sun-stops F sets how many stops down a fully sunlit view is exposed (the renderer's 1.5 when absent), --air-sky-tint F how much of its colour the sky's light on the stage keeps (1 when absent, 0 grey), and --air-clouds clear|dimpled|partly|broken|heavy, --air-clock HH:MM (local solar) and --air-day N (of the year) the sky, hour and date the stage is driven at when the player names none; without them the stage is unchanged. --ground-material BAND,TINT (with --ground-detail; off by default) draws the near ground's layers as materials, each photo's colour with its height map (`*height*` or `*disp*` in its folder) mixed by height over BAND (0.1 to 0.2) and tinted by the near picture to the power TINT (1 keeps the picture's colour on the whole, 0 the materials' own; `ReRbrLayerHeight`); drawn only. --tuft-cards DIR draws the verge tufts from photographed clumps (`DIR/grass-0.png`, `grass-1.png`, likewise `straw`, `weed`, `shade`: square 8-bit RGBA side views, the clump on the bottom edge), graded to the drawn tufts' colours, on square cards; drawn only. --mud-detail DIR lays the road dirt (the sections' hand-set mud and the side-road and track mouths' mud) from photo layers (CC0 Poly Haven `dirty_concrete`, `brown_mud`, `brown_mud_dry`, `dirt_aerial_02` in DIR): a pale dried-mud film with dark clods, soil spilling at the paved edge and faint tyre streaks; drawn only. Without it the procedural aprons are built, unchanged. --grass-fx \"KEY=VALUE;...\" (or an empty list) dresses the near ground for the renderer's GPU grass (`viewer --enhance grass`; drawn only): the near and vista ground tiles carry `ReRbrGrass=1`, a one-byte-a-metre cover map (PNG, 0 where no grass grows: ground whose picture is not green, olive or straw, and under woods' crowns) and a November atlas of clumps go in `Textures.zip`, and `settings.ini` gets the `[ReRbrGrass]` section (the keys given replace its defaults: `size`, `luminance`, `mask`...); without it the stage is unchanged.

  rbr-track-maker locate --stage DIR (--s M | --d M | --t SEC --alignment FILE) (--pixel X,Y | --map E,N[,Z]) [--lidar DIR]

locate turns a video pixel into a map position (a ray from the driveline camera over the LiDAR surface) and a map point into a pixel; `locate --help` has the rest.

  rbr-track-maker where --stage DIR [--route ROUTE.geojson] (--s M | --route-m M) [--lateral L]
  rbr-track-maker labels --stage DIR --s M --out FILE.json [--objects FILE] [--edits FILE|DIR ...] [--lidar DIR] [--route FILE]

where gives the map position and heading at a driveline s of the full stage (the one authoring distance) and converts route metres; labels projects a sheet's building ids, edits entries and trees; see `where --help`, `labels --help`. `build --full-stage DIR` makes a piece build take the full stage's driveline `s` for its sheets and labels (`tm-build.json` `s_offset`); the hand lists are route metres either way, converted on the piece's own line. `build --objects FILE` writes the generated buildings (ids, rings, heights) and trees for labels and `locate --what`. --edits may repeat or name a directory: the *.json files merge in file-name order, a warning names entries two files both address.

  rbr-track-maker props-index --assets DIR [--out DIR/props-index.json]

props-index scans DIR (the props library: Poly Haven folders with a SOURCE.json each, fitted Sketchfab folders with their license.txt) for glTF and GLB models under CC0 or CC-BY and writes their index (ids, names, categories, unit, measured size, credits) for the editor and `build`; what it leaves out is listed on stderr.

  rbr-track-maker osm-check --route ROUTE.geojson --from KM --to KM --cache DIR --out DIR [--lidar DIR]
  rbr-track-maker road-fit --route ROUTE.geojson --from KM --to KM --cache DIR --lidar DIR --out DIR [--picc DIR] [--osm-roads guide|paved|sideroads|off]

osm-check writes the fitted line's offset to OSM's highway centre line (and the raw route's, and the LiDAR paved strip's middle) every 5 m as DIR/offsets.csv with ways.csv, fitted.csv and stubs.csv for scripts/osm-overlay.py, and prints the distributions, the places where they disagree and OSM's bridge, width and surface tags along the route.

  rbr-track-maker poles --route ROUTE.geojson --from KM --to KM --lidar DIR --out FILE.json [--half-width M] [--picc DIR [--picc-bare M]] [--osm-power --cache DIR]
  rbr-track-maker picc --picc DIR --out FILE.json [--route ROUTE.geojson --to KM [--from KM]]
  rbr-track-maker trees --route ROUTE.geojson --from KM --to KM --lidar DIR --out FILE.json [--half-width M]
         [--road-half-width M] [--shrub-reach M] [--smooth M]

trees finds the trees within --half-width M (default 150) of the route's FROM..TO stretch in SPW's LiDAR tiles
(*.laz in DIR, EPSG:3812) and writes them as JSON: crown centre e, n (EPSG:3812), ground_z, height, crown_radius and
kind (conifer or broadleaf) each. Trees whose centre is within --road-half-width + 1 m (default 4.5 + 1) of the route
are dropped. Heights are above the tiles' own ground points. Shrubs (kind shrub: bushes, hedges and scrub of 0.5-3 m
from the returns under the trees' 3 m) are found within --shrub-reach M (default 40, 0 for none) of the route. A summary goes to stderr.

  rbr-track-maker lidar-map --route ROUTE.geojson --from KM --to KM --lidar DIR --cache DIR [--res M] [--tile M]
         [--half-width M]

lidar-map bakes the editor map's LiDAR backdrop once per stage: georeferenced PNG tiles of the corridor `half` metres
(default 200) either side of the route's FROM..TO stretch, at `res` metres per pixel (default 0.5) in tiles of `tile`
metres (default 128), into DIR/lidar-map/<res>/<E0>_<N0>_<side>.png beside the orthophoto's own cache. Each tile
colours the highest returns (ground by height shade, vegetation green by height, buildings red, water blue, wires
yellow, bridges orange) over a hillshade of the ground. Tiles already baked are kept. The viewer's map mode (`--map-data
DIR`, else the stage folder tm-build.json's `source` names) reads them like the orthophoto's.

poles finds utility poles (columns of unclassified returns), high-voltage pylons and their wires (class 15) within
--half-width M (default 300) of the route and writes them as JSON; `build --poles FILE` draws poles with three wires a span,
pylons and wires, and gives the poles within 15 m of the road collision. Poles on the paved strip are dropped. poles --picc DIR
(PICC layer files from scripts/picc-fetch.py, SPW, CC BY 4.0) adds the survey's poles that no column of returns gave, where a
non-vegetation return at least 4 m high stands within 1.5 m of them (--picc-bare M: also those with none, M m high).
--osm-power (with --cache DIR, the stage's cache) fetches the mapped `power=line|minor_line` ways and `power=pole|tower`
nodes (Overpass, ODbL, kept in DIR/osm as `power_*.json`): a pole within 6 m of a mapped way runs medium voltage (concrete,
three wires, 11 m where the returns found none), every other pole low voltage (concrete, one cable, 9 m); the medium-voltage
spans follow the ways' order and the low-voltage ones link along the road, same side first. picc writes DIR's poles, pylons, isolated trees, hedges, fences,
walls and banks as one bake JSON (with --route, also `fence_runs` in the --fences list's form).";

/// How far (m) from the route the PICC survey's fences and walls are drawn (`--barriers osm+picc`).
const PICC_REACH: f64 = 30.;

/// The zoom of the vista's terrain: 6 m pixels at Chevron, finer than its cells.
const VISTA_ZOOM: u8 = 13;

/// The default reach of the vista and the far ring, metres: the renderer's far plane (`coords::FAR`) is 10 km.
const VISTA_DEFAULT: f64 = 10_000.;

/// Mapterhorn's z13-18 archives, one per zoom-6 tile (33/21: 5.6-11.3 E, 48.9-52.5 N); a tile's archive is the one of
/// its zoom-6 ancestor, so a far ring crossing 5.625 E (6-32-21) finds its tiles.
const TERRAIN: &str = "https://download.mapterhorn.com/6-33-21.pmtiles";
const TERRAIN_DIR: &str = "https://download.mapterhorn.com/";

pub fn main_entry(args: impl IntoIterator<Item = String>) {
    crate::timing::start();
    if let Err(error) = run(args) {
        eprintln!("rbr-track-maker: {error}");
        std::process::exit(1);
    }
}

pub fn run(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut args = args.into_iter();
    match args.next().as_deref() {
        None | Some("help" | "-h" | "--help") => {
            println!("{HELP}");
            Ok(())
        }
        Some("build") => build_command(args),
        Some("trees") => trees_command(args),
        Some("lidar-map") => crate::lidar_map::command(args),
        Some("poles") => poles_command(args),
        Some("picc") => picc_command(args),
        Some("osm-check") => osm_check_command(args),
        Some("road-fit") => road_fit_command(args),
        Some("props-index") => crate::propindex::command(args),
        Some("locate") => crate::locate::command(args),
        Some("where") => crate::authoring::command(args),
        Some("labels") => crate::labels::command(args),
        Some(other) => Err(format!("unknown command {other}; see --help")),
    }
}

#[derive(Default)]
struct BuildArgs {
    lidar: Option<PathBuf>,
    half_width: Option<f64>,
    road_half_width: Option<f64>,
    shrub_reach: Option<f64>,
    route: Option<PathBuf>,
    from: Option<f64>,
    to: Option<f64>,
    cache: Option<PathBuf>,
    name: Option<String>,
    out: Option<PathBuf>,
    replace: bool,
    no_fit: bool,
    building_detail: bool,
    width: Option<f64>,
    smooth: Option<f64>,
    zoom: Option<u8>,
    vista: Option<f64>,
    margin: Option<f64>,
    terrain: Option<String>,
    ortho: Option<bool>,
    title: Option<String>,
    trees: Option<PathBuf>,
    poles: Option<PathBuf>,
    picc: Option<PathBuf>,
    picc_bare: Option<f64>,
    osm_power: bool,
    tree_models: Option<PathBuf>,
    props_index: Option<PathBuf>,
    sign_faces: Option<PathBuf>,
    hedge_sections: Option<PathBuf>,
    tree_set: Option<PathBuf>,
    ground_material: Option<[f32; 2]>,
    tuft_cards: Option<PathBuf>,
    mud_detail: Option<PathBuf>,
    road_texture: Option<PathBuf>,
    road_look: Option<PathBuf>,
    gutters: Option<PathBuf>,
    ground_detail: Option<PathBuf>,
    woods_detail: Option<PathBuf>,
    surf_ground: Option<PathBuf>,
    surf_woods: Option<PathBuf>,
    near_res: Option<f64>,
    paved_width: Option<bool>,
    road_source: Option<String>,
    road_line: Option<String>,
    paved_dump: Option<PathBuf>,
    rock: Option<String>,
    rock_bare: Option<String>,
    rock_dump: Option<PathBuf>,
    section_dump: Option<PathBuf>,
    buildings: Option<String>,
    barriers: Option<String>,
    props: Option<String>,
    edits: Vec<PathBuf>,
    full_stage: Option<PathBuf>,
    objects: Option<PathBuf>,
    guardrails: Option<PathBuf>,
    fences: Option<PathBuf>,
    osm_roads: Option<String>,
    yards: Option<String>,
    understorey: Option<String>,
    verge_grass: Option<String>,
    rally_people: Option<String>,
    rally_furniture: Option<String>,
    rally_ends: Option<String>,
    rally_art: Option<PathBuf>,
    near_detail: bool,
    near_mesh: bool,
    far_trees: bool,
    bank_props: bool,
    tree_scatter: bool,
    verge_cut: Option<String>,
    road_rough: Option<String>,
    lod_reach: Option<String>,
    road_edge: Option<String>,
    building_reach: Option<f64>,
    air_saturation: Option<f64>,
    air_exposure: Option<f64>,
    air_sun_tint: Option<String>,
    air_grade: Option<PathBuf>,
    air_sun_stops: Option<f64>,
    air_sky_tint: Option<f64>,
    air_clouds: Option<String>,
    air_clock: Option<String>,
    air_day: Option<f64>,
    grass_fx: Option<String>,
    ground_class: Option<PathBuf>,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<BuildArgs, String> {
    let mut a = BuildArgs::default();
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        if flag == "--osm-power" {
            a.osm_power = true;
            continue;
        }
        if flag == "--replace"
            || flag == "--no-fit"
            || flag == "--building-detail"
            || flag == "--near-detail"
            || flag == "--near-mesh"
            || flag == "--far-trees"
            || flag == "--bank-props"
            || flag == "--tree-scatter"
        {
            *(if flag == "--replace" {
                &mut a.replace
            } else if flag == "--no-fit" {
                &mut a.no_fit
            } else if flag == "--building-detail" {
                &mut a.building_detail
            } else if flag == "--near-detail" {
                &mut a.near_detail
            } else if flag == "--far-trees" {
                &mut a.far_trees
            } else if flag == "--bank-props" {
                &mut a.bank_props
            } else if flag == "--tree-scatter" {
                &mut a.tree_scatter
            } else {
                &mut a.near_mesh
            }) = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let number = |v: &str| v.parse::<f64>().map_err(|_| format!("{flag}: not a number: {v}"));
        match flag.as_str() {
            "--route" => a.route = Some(value.into()),
            "--from" => a.from = Some(number(&value)?),
            "--to" => a.to = Some(number(&value)?),
            "--cache" => a.cache = Some(value.into()),
            "--name" => a.name = Some(value),
            "--lidar" => a.lidar = Some(value.into()),
            "--paved-width" => {
                a.paved_width = Some(match value.as_str() {
                    "lidar" => true,
                    "off" => false,
                    _ => return Err(format!("--paved-width: lidar or off, not {value}")),
                })
            }
            "--road-source" => a.road_source = Some(value),
            "--road-line" => a.road_line = Some(value),
            "--paved-dump" => a.paved_dump = Some(value.into()),
            "--rock" => a.rock = Some(value),
            "--rock-bare" => a.rock_bare = Some(value),
            "--rock-dump" => a.rock_dump = Some(value.into()),
            "--section-dump" => a.section_dump = Some(value.into()),
            "--half-width" => a.half_width = Some(number(&value)?),
            "--road-half-width" => a.road_half_width = Some(number(&value)?),
            "--shrub-reach" => a.shrub_reach = Some(number(&value)?),
            "--out" => a.out = Some(value.into()),
            "--width" => a.width = Some(number(&value)?),
            "--smooth" => a.smooth = Some(number(&value)?),
            "--zoom" => a.zoom = Some(value.parse().map_err(|_| format!("--zoom: not a zoom: {value}"))?),
            "--vista" => a.vista = Some(number(&value)?),
            "--margin" => a.margin = Some(number(&value)?),
            "--terrain" => a.terrain = Some(value),
            "--ortho" => {
                a.ortho = Some(match value.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("--ortho: on or off, not {value}")),
                })
            }
            "--title" => a.title = Some(value),
            "--trees" => a.trees = Some(value.into()),
            "--poles" => a.poles = Some(value.into()),
            "--picc" => a.picc = Some(value.into()),
            "--picc-bare" => a.picc_bare = Some(number(&value)?),
            "--tree-models" => a.tree_models = Some(value.into()),
            "--props-index" => a.props_index = Some(value.into()),
            "--sign-faces" => a.sign_faces = Some(value.into()),
            "--hedge-sections" => a.hedge_sections = Some(value.into()),
            "--tree-set" => a.tree_set = Some(value.into()),
            "--road-texture" => a.road_texture = Some(value.into()),
            "--road-look" => a.road_look = Some(value.into()),
            "--gutters" => a.gutters = Some(value.into()),
            "--ground-detail" => a.ground_detail = Some(value.into()),
            "--woods-detail" => a.woods_detail = Some(value.into()),
            "--tuft-cards" => a.tuft_cards = Some(value.into()),
            "--mud-detail" => a.mud_detail = Some(value.into()),
            "--ground-material" => {
                let v: Vec<f32> = value
                    .split(',')
                    .map(|x| x.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .map_err(|e| format!("--ground-material: {e}"))?;
                match v.as_slice() {
                    &[d, k] if d > 0. && (0. ..=1.).contains(&k) => a.ground_material = Some([d, k]),
                    _ => return Err("--ground-material wants BAND,TINT (BAND > 0, TINT 0 to 1)".into()),
                }
            }
            "--surf-ground" => a.surf_ground = Some(value.into()),
            "--surf-woods" => a.surf_woods = Some(value.into()),
            "--buildings" => a.buildings = Some(value),
            "--barriers" => a.barriers = Some(value),
            "--props" => a.props = Some(value),
            "--edits" => a.edits.push(value.into()),
            "--full-stage" => a.full_stage = Some(value.into()),
            "--objects" => a.objects = Some(value.into()),
            "--guardrails" => a.guardrails = Some(value.into()),
            "--fences" => a.fences = Some(value.into()),
            "--osm-roads" => a.osm_roads = Some(value),
            "--yards" => a.yards = Some(value),
            "--understorey" => a.understorey = Some(value),
            "--verge-grass" => a.verge_grass = Some(value),
            "--rally-people" => a.rally_people = Some(value),
            "--rally-furniture" => a.rally_furniture = Some(value),
            "--rally-ends" => a.rally_ends = Some(value),
            "--rally-art" => a.rally_art = Some(value.into()),
            "--verge-cut" => a.verge_cut = Some(value),
            "--road-rough" => a.road_rough = Some(value),
            "--lod-reach" => a.lod_reach = Some(value),
            "--road-edge" => a.road_edge = Some(value),
            "--building-reach" => a.building_reach = Some(number(&value)?),
            "--near-res" => a.near_res = Some(number(&value)?),
            "--air-saturation" => a.air_saturation = Some(number(&value)?),
            "--air-exposure" => a.air_exposure = Some(number(&value)?),
            "--air-sun-tint" => a.air_sun_tint = Some(value),
            "--air-grade" => a.air_grade = Some(value.into()),
            "--air-sun-stops" => a.air_sun_stops = Some(number(&value)?),
            "--air-sky-tint" => a.air_sky_tint = Some(number(&value)?),
            "--air-clouds" => a.air_clouds = Some(value),
            "--air-clock" => a.air_clock = Some(value),
            "--air-day" => a.air_day = Some(number(&value)?),
            "--grass-fx" => a.grass_fx = Some(value),
            "--ground-class" => a.ground_class = Some(value.into()),
            _ => return Err(format!("unknown option {flag}; see --help")),
        }
    }
    Ok(a)
}

/// The fitted arc under route metre `s`: the hand lists' distances are route metres (read off the video) while the build
/// matches them against arcs of the fitted line, which cuts bends and falls short of the route. `route` is the route
/// polyline (arc 0 at its start), `fitted` the fitted line of the cut being built.
pub(crate) fn route_to_arc(route: &Line, fitted: &Line, s: f64) -> f64 {
    let p = route.sample(s.clamp(0., route.length())).0;
    rbr_btb_writer::road::project(fitted, [p[0], p[1], 0.]).0
}

fn fitted_to_route(route: &Line, fitted: &Line, s: f64) -> f64 {
    let p = fitted.sample(s.clamp(0., fitted.length())).0;
    rbr_btb_writer::road::project(route, [p[0], p[1], 0.]).0
}

/// Hand-list `from`/`to` from route metres (read off the video) to arcs of this cut's fitted line, dropping what the cut
/// does not cover: the guard rails, fences, gutters and the road look's sections, markings, damp and verges (the props' own
/// conversion is beside it). Every range goes through [`route_to_arc`], cut to the route metres `lo..hi` the cut covers:
/// a route point far outside a piece projects onto whatever part of its line lies nearest (a marking from 8.9 to 10.2 km
/// ended in the middle of the piece 9.0-9.25 km, and began in the middle of 10.0-10.5).
fn hand_lists_to_arc(
    to_arc: &dyn Fn(f64) -> f64,
    lo: f64,
    hi: f64,
    rails: &mut Vec<barriers::Rail>,
    fences: &mut Vec<barriers::Fence>,
    gutters: Option<&mut Vec<crate::gutters::Run>>,
    look: Option<&mut crate::look::Look>,
) {
    let covers = |from: f64, to: f64| from <= hi && to >= lo;
    let convert = |from: &mut f64, to: &mut f64| (*from, *to) = (to_arc(from.max(lo)), to_arc(to.min(hi)));
    rails.retain(|r| covers(r.from, r.to));
    rails.iter_mut().for_each(|r| convert(&mut r.from, &mut r.to));
    fences.retain(|f| covers(f.from, f.to));
    fences.iter_mut().for_each(|f| convert(&mut f.from, &mut f.to));
    if let Some(g) = gutters {
        g.retain(|g| covers(g.from, g.to));
        g.iter_mut().for_each(|g| convert(&mut g.from, &mut g.to));
    }
    if let Some(l) = look {
        l.sections.retain(|s| covers(s.from, s.to));
        l.sections.iter_mut().for_each(|s| {
            convert(&mut s.from, &mut s.to);
            s.runs.iter_mut().for_each(|(a, b)| convert(a, b));
        });
        l.markings.retain(|m| covers(m.from, m.to));
        l.markings.iter_mut().for_each(|m| convert(&mut m.from, &mut m.to));
        l.damp.retain(|d| covers(d.from, d.to));
        l.damp.iter_mut().for_each(|d| convert(&mut d.from, &mut d.to));
        l.verges.retain(|v| covers(v.from, v.to));
        l.verges.iter_mut().for_each(|v| convert(&mut v.from, &mut v.to));
    }
}

/// The first LineString's points of a GeoJSON file, `[lon, lat]` degrees.
pub fn route_points(text: &str) -> Result<Vec<[f64; 2]>, String> {
    let json: serde_json::Value = serde_json::from_str(text.trim().trim_matches('\'')).map_err(|e| e.to_string())?;
    let geometries = match json["type"].as_str() {
        Some("FeatureCollection") => json["features"].as_array().cloned().unwrap_or_default(),
        Some("Feature") => vec![json.clone()],
        _ => vec![serde_json::json!({ "geometry": json })],
    };
    let line = geometries
        .iter()
        .map(|f| &f["geometry"])
        .find(|g| g["type"] == "LineString")
        .ok_or("no LineString in the route")?;
    line["coordinates"]
        .as_array()
        .ok_or("LineString without coordinates")?
        .iter()
        .map(|p| match (p[0].as_f64(), p[1].as_f64()) {
            (Some(lon), Some(lat)) => Ok([lon, lat]),
            _ => Err(format!("bad coordinate {p}")),
        })
        .collect()
}

/// The longitude and latitude ranges of the box about `line`'s points grown by `margin` metres.
fn bounds(line: &Line, margin: f64) -> ((f64, f64), (f64, f64)) {
    let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &line.points {
        for k in 0..2 {
            min[k] = min[k].min(p[k] - margin);
            max[k] = max[k].max(p[k] + margin);
        }
    }
    let corners =
        [[min[0], min[1]], [min[0], max[1]], [max[0], min[1]], [max[0], max[1]]].map(|[e, n]| geo::from_lambert(e, n));
    let range = |k: usize| corners.iter().map(|c| c[k]).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    (range(0), range(1))
}

/// The part of `line` between arc lengths `from` and `to`, its ends interpolated.
fn cut(line: &Line, from: f64, to: f64) -> Line {
    let mut points = vec![line.sample(from).0];
    let mut width = vec![line.width_at(from)];
    for i in 0..line.points.len() {
        if line.at[i] > from && line.at[i] < to {
            points.push(line.points[i]);
            width.push(line.width[i]);
        }
    }
    points.push(line.sample(to).0);
    width.push(line.width_at(to));
    Line::new(points, width)
}

/// The route file's line in the stage frame (cleaned, smoothed over `smooth` m, every metre, `width` wide) with its
/// WGS84 points, after checking that `from_km..to_km` lies on it.
fn read_route(
    route: &Path,
    from_km: f64,
    to_km: f64,
    width: f64,
    smooth: f64,
) -> Result<(Vec<[f64; 2]>, Line), String> {
    if !(to_km > from_km && from_km >= 0.) {
        return Err("--from must be at least 0 and before --to".into());
    }
    let text = std::fs::read_to_string(route).map_err(|e| format!("{}: {e}", route.display()))?;
    let wgs = route_points(&text)?;
    let projected: Vec<[f64; 2]> = wgs.iter().map(|&[lon, lat]| geo::to_lambert(lon, lat)).collect();
    let plan = route::smooth(&route::clean(&projected), 1., smooth);
    let full = Line::new(plan.iter().map(|&[e, n]| [e, n, 0.]).collect(), vec![width; plan.len()]);
    if to_km * 1000. > full.length() {
        return Err(format!("--to {to_km} km is past the route's end ({:.3} km)", full.length() / 1000.));
    }
    Ok((wgs, full))
}

/// The stretch FROM..TO km of the route with `--margin` metres more at both ends (as far as the route goes), for the
/// commands that bake a stage's inputs.
fn cut_with_margin(full: &Line, from_km: f64, to_km: f64, margin: Option<f64>) -> Line {
    let m = margin.unwrap_or(0.);
    cut(full, (from_km * 1000. - m).max(0.), (to_km * 1000. + m).min(full.length()))
}

/// The route file's polyline as the build uses it (cleaned, smoothed over 2 m, every metre), in map metres.
pub(crate) fn route_polyline(route: &Path) -> Result<Vec<[f64; 2]>, String> {
    let (_, full) = read_route(route, 0., 0.001, 4.5, 2.)?;
    Ok(full.points.iter().map(|p| [p[0], p[1]]).collect())
}

/// Starts decoding, in the background, the LiDAR tiles within reach of a short `line` (a piece: eight tiles at most; a whole stage
/// reads its tiles one after another), for the road, verge, bridge and building steps to find decoded ([`lidar::read`]).
fn prefetch_lidar(dir: &Path, line: &Line) {
    let (dir, points) = (dir.to_path_buf(), line.points.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>());
    rayon::spawn(move || {
        use rayon::prelude::*;
        let Ok(tiles) = laz_tiles(&dir) else { return };
        let reach = 260.;
        let near: Vec<_> = tiles
            .into_iter()
            .filter(|tile| {
                lidar::bounds(tile).is_ok_and(|t| {
                    points.iter().any(|p| {
                        p[0] > t[0] - reach && p[0] < t[2] + reach && p[1] > t[1] - reach && p[1] < t[3] + reach
                    })
                })
            })
            .collect();
        if near.len() <= 8 {
            near.par_iter().for_each(|tile| lidar::preload(tile));
        }
    });
}

fn build_command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let a = parse(args)?;
    let air = air_grade(&a)?;
    let route = a.route.ok_or("--route required")?;
    let (from_km, to_km) = (a.from.ok_or("--from required")?, a.to.ok_or("--to required")?);
    let cache = a.cache.ok_or("--cache required")?;
    crate::memo::set_cache(Some(&cache));
    let (width, zoom) = (a.width.unwrap_or(4.5), a.zoom.unwrap_or(17));
    let (wgs, full) = read_route(&route, from_km, to_km, width, a.smooth.unwrap_or(2.))?;
    let (from, to) = (from_km * 1000., to_km * 1000.);
    // The stage keeps its margins before the start and after the finish (`Course`); 10 m more so it is not cut short.
    let margins = a.margin.map_or([50., 40.], |m| [m, m]);
    let (lo, hi) = ((from - margins[0] - 10.).max(0.), (to + margins[1] + 10.).min(full.length()));
    let road_source = a.road_source.as_deref().unwrap_or("lidar");
    if !matches!(road_source, "lidar" | "picc") {
        return Err(format!("--road-source: lidar or picc, not {road_source}"));
    }
    let pave = a.paved_width.unwrap_or(a.lidar.is_some() || road_source == "picc");
    let picc_edges = if pave && road_source == "picc" {
        let source = crate::picc::road_edges(a.picc.as_deref().ok_or("--road-source picc needs --picc DIR")?)?;
        Some((crate::roadfit::RoadEdges::new(&source), source.len()))
    } else {
        None
    };
    // The road look's unpaved stretches (route metres), and OSM's unpaved ways about them: the lanes' own lines.
    let hand_look = a.road_look.as_deref().map(crate::look::Look::load).transpose()?;
    let loose = hand_look.as_ref().map_or_else(Vec::new, crate::look::Look::loose);
    // The look's hand widths over the route metres this cut covers (as `hand_lists_to_arc` cuts its lists).
    // Where it paints a centre line, and the gutters (the file's and its own): a hand width is the asphalt between them.
    let centred = hand_look.as_ref().map_or_else(Vec::new, crate::look::Look::centred);
    let mut hand_gutters = a.gutters.as_deref().map(crate::gutters::load).transpose()?.unwrap_or_default();
    hand_gutters.extend(hand_look.as_ref().map_or(&[][..], |l| &l.gutters[..]).iter().cloned());
    let hand_widths: Vec<crate::look::Width> =
        hand_look.map(|l| l.widths.into_iter().filter(|w| w.from <= hi && w.to >= lo).collect()).unwrap_or_default();
    let lane_ways = if loose.is_empty() || matches!(a.osm_roads.as_deref(), None | Some("off")) {
        Vec::new()
    } else {
        let on_lane = |s: &f64| loose.iter().any(|l| (l.0 - 50. ..l.1 + 50.).contains(s));
        let about: Vec<[f64; 2]> =
            full.points.iter().zip(&full.at).filter(|(_, s)| on_lane(s)).map(|(p, _)| [p[0], p[1]]).collect();
        let ways = if about.is_empty() { Vec::new() } else { crate::osm::fetch_highways(&cache, &about)? };
        ways.into_iter().filter(osmroads::unpaved).map(|w| w.line).collect()
    };
    // The line the road is looked for about: the route, moved onto the surveyed road (an unpaved lane's way where the
    // survey holds none) where the published line lies further off it than the fit reaches. Route metres stay the
    // published line's (`route_to_arc` projects them).
    let line = match picc_edges.as_ref().filter(|_| !a.no_fit) {
        Some((edges, _)) => {
            let (moved, stretches) = edges.onto_survey(&full, &crate::roadfit::RoadEdges::new(&lane_ways), &loose);
            for (start, end, most) in &stretches {
                say!("route {start:.0}-{end:.0} m: the surveyed road or the lane's way lies up to {most:+.1} m beside it (left +), moved onto it");
            }
            let on = |s: f64| route_to_arc(&full, &moved, s);
            if stretches.is_empty() {
                cut(&full, lo, hi)
            } else {
                cut(&moved, on(lo), on(hi))
            }
        }
        None => cut(&full, lo, hi),
    };
    if let Some(dir) = a.lidar.clone() {
        prefetch_lidar(&dir, &line);
    }

    // The terrain over the line's box and the modelled ground around it.
    let options = Options::new(PathBuf::new(), String::new());
    let (lon, lat) = bounds(&line, options.ground_half_width + 50.);
    let terrain = a.terrain.unwrap_or_else(|| TERRAIN.into());
    say!("terrain {terrain} z{zoom}: lon {:.5}..{:.5}, lat {:.5}..{:.5}", lon.0, lon.1, lat.0, lat.1);
    let dem = assemble(&terrain, zoom, lon, lat, &cache.join("dem"))?;
    let chart = dem.chart();
    let ground = |x: f64, y: f64| chart.height(x, y);
    let vista = a.vista.unwrap_or(VISTA_DEFAULT);
    if vista < 0. {
        return Err("--vista must be 0 or more".into());
    }
    let far = if vista > options.ground_half_width {
        let (lon, lat) = bounds(&line, vista + 50.);
        say!("vista z{VISTA_ZOOM}: lon {:.5}..{:.5}, lat {:.5}..{:.5}", lon.0, lon.1, lat.0, lat.1);
        Some(assemble(&terrain, VISTA_ZOOM, lon, lat, &cache.join("dem"))?)
    } else {
        None
    };
    let far_chart = far.as_ref().map(crate::dem::Dem::chart);
    let far_ground = |x: f64, y: f64| far_chart.as_ref().and_then(|c| c.height(x, y));
    let line = if a.no_fit {
        line
    } else {
        let (fitted, share) = profile::fit(&line, &ground, width);
        let widths =
            (fitted.width.iter().copied().fold(f64::MAX, f64::min), fitted.width.iter().copied().fold(0., f64::max));
        say!("road found at {:.0} % of stations, width {:.1}..{:.1} m", share * 100., widths.0, widths.1);
        fitted
    };
    // PICC's edges, the LiDAR's ground and canopy and the photo, read once for the road's line and its paved strip.
    let mut picc_road = if let Some((edges, lines)) = picc_edges {
        let (cloud, canopy) = match a.lidar.as_deref() {
            Some(dir) => {
                let (cloud, canopy) = crate::roadfit::load(&laz_tiles(dir)?, &line, 12.)?;
                (cloud, Some(canopy))
            }
            None => (paved::Cloud::empty(), None),
        };
        Some((cloud, canopy, crate::roadfit::Ortho::new(&cache), edges, lines))
    } else {
        None
    };
    let on_strip = match a.road_line.as_deref() {
        None | Some("paved") => !a.no_fit,
        Some("fit") => false,
        Some(other) => return Err(format!("--road-line: paved or fit, not {other}")),
    };
    // As arcs of a line: the strip keeps to a lane's width along them.
    let lanes = |line: &Line| -> Vec<(f64, f64)> {
        loose.iter().map(|&(a, b)| (route_to_arc(&full, line, a), route_to_arc(&full, line, b))).collect()
    };
    let line = match picc_road.as_ref().filter(|_| on_strip) {
        Some((cloud, canopy, photo, edges, _)) => {
            let (strips, used) = crate::roadfit::strips_picc_primary(
                &line,
                cloud,
                canopy.as_ref(),
                Some(photo),
                None,
                edges,
                &lanes(&line),
            );
            let centred = crate::centre::line(&line, &strips, &crate::roadfit::picc_coverage(&line, edges));
            say!(
                "road line on the paved strip's middle: {} of {} stations surveyed; {:.1} m long (fit {:.1} m)",
                used.picc_pairs,
                used.stations,
                centred.length(),
                line.length()
            );
            centred
        }
        None => line,
    };
    // The hand lists' distances are route metres (read off the video); the build places them as arcs of the fitted line,
    // which cuts bends and falls short of the route (tens of metres late in the stage): the fitted arc under each route point.
    let to_arc = |s: f64| route_to_arc(&full, &line, s);
    // The start and finish too: `--to` at the route's last metre is the route's own finish point (an arc of the line, the
    // arc `to - lo` fell over 100 m short of it at Chevron's finish where the fit snaked).
    let (start, finish) = (to_arc(from), to_arc(to));
    say!("start at route {from:.0} m, line {start:.1} m; finish at route {to:.0} m, line {finish:.1} m");
    let guide = match a.osm_roads.as_deref() {
        None | Some("off") => None,
        Some("guide" | "paved" | "sideroads") => {
            let g = osmroads::Guide::new(&cache, &line)?;
            say!("osm roads: {} highway ways near, {} side-road stubs at junctions", g.ways.len(), g.stubs.len());
            Some(g)
        }
        Some(other) => return Err(format!("--osm-roads: guide, paved, sideroads or off, not {other}")),
    };
    // `guide` does both; `paved` only the strips' prior and mouth clamp, `sideroads` only the stubs.
    let (use_strips, use_stubs) = match a.osm_roads.as_deref() {
        Some("paved") => (true, false),
        Some("sideroads") => (false, true),
        _ => (true, true),
    };
    let mut side_roads: Vec<osmroads::SideRoad> = Vec::new();
    // The survey's borders of paved ground, for the junctions' real outlines.
    let borders = a.picc.as_deref().map(crate::picc::paved_borders).transpose()?.unwrap_or_default();
    let mut cut_input = None;
    let paved = if pave {
        let (cloud, mut strips) = match road_source {
            "lidar" => {
                let dir = a.lidar.as_deref().ok_or("--road-source lidar needs --lidar DIR")?;
                let cloud = paved::Cloud::load(&laz_tiles(dir)?, &line, 12.)?;
                let strips = paved::along(&cloud, &line);
                (cloud, strips)
            }
            "picc" => {
                let (cloud, canopy, photo, edges, lines) = picc_road.take().expect("read with the road source");
                let osm = guide.as_ref().map(|g| g.samples.as_slice());
                let (strips, used) = crate::roadfit::strips_picc_primary(
                    &line,
                    &cloud,
                    canopy.as_ref(),
                    Some(&photo),
                    osm,
                    &edges,
                    &lanes(&line),
                );
                // On lanes PICC's pair is the asphalt's outer bound (`paved::lanes_inside`); the line pass above keeps it.
                let centred: Vec<(f64, f64)> = centred
                    .iter()
                    .map(|&(a, b)| (route_to_arc(&full, &line, a), route_to_arc(&full, &line, b)))
                    .collect();
                let inside = paved::lanes_inside(&strips, &centred);
                let narrowed = inside.iter().zip(&strips).filter(|(a, b)| a != b).count();
                let mut strips = inside;
                let widened = crate::roadfit::mains_out(&mut strips, &centred, &edges, &line);
                say!("main roads: {widened} stations on the look's centre lines widened to the survey's edges");
                say!(
                    "lane widths: {narrowed} of {} stations off the look's centre lines take PICC's pair less {} m \
                     (none without centre lines)",
                    strips.len(),
                    paved::LANE_MARGIN
                );
                let mut clamped = 0;
                if let Some(g) = guide.as_ref().filter(|_| use_stubs) {
                    (strips, clamped) = osmroads::clamp_mouths(&strips, &g.ways, &g.stubs);
                }
                say!(
                    "PICC-primary road: {} lines; {} of {} stations paired; LiDAR {}, photo {}, OSM {}; {} side-road stations clamped",
                    lines, used.picc_pairs, used.stations, used.lidar, used.photo, used.osm, clamped
                );
                (cloud, strips)
            }
            _ => unreachable!(),
        };
        if road_source == "lidar" {
            if let Some(g) = guide.as_ref().filter(|_| use_strips) {
                let (assisted, done) = osmroads::assist(&strips, &g.samples, &g.ways, &g.stubs);
                say!(
                    "osm roads: {} strips dropped (middle over 2.5 m from OSM), {} stations filled from OSM, {} edges held across side-road mouths",
                    done.rejected, done.filled, done.clamped
                );
                strips = assisted;
            }
        }
        let found = strips.iter().filter(|s| s.edges.is_some()).count();
        let extents = if road_source == "picc" { paved::extents_fitted(&strips) } else { paved::extents(&strips) };
        let by_hand: Vec<(f64, f64, f64)> = hand_widths
            .iter()
            .map(|w| (route_to_arc(&full, &line, w.from.max(lo)), route_to_arc(&full, &line, w.to.min(hi)), w.width))
            .collect();
        if !by_hand.is_empty() {
            say!("road look: {} hand widths", by_hand.len());
        }
        let inset = crate::gutters::Inset::new(&hand_gutters, &|s| route_to_arc(&full, &line, s), line.length());
        let extents = paved::hand_widths(extents, &by_hand, &|s| inset.at(s).iter().sum());
        let [lo, hi] = paved::at_points(&line, &extents);
        say!("paved edges' second difference over 2 m stations, rms {:.4} m", paved::wobble(&extents));
        let mut widths: Vec<f64> = lo.iter().zip(&hi).map(|(l, h)| h - l).collect();
        widths.sort_by(f64::total_cmp);
        let q = |f: f64| widths[((widths.len() - 1) as f64 * f) as usize];
        say!(
            "paved strip found at {:.0} % of stations, width {:.1} m (p10 {:.1}, p90 {:.1})",
            100. * found as f64 / strips.len().max(1) as f64,
            q(0.5),
            q(0.1),
            q(0.9)
        );
        if let Some(out) = &a.paved_dump {
            paved::dump(&line, &strips, out)?;
        }
        if let Some(g) = guide.as_ref().filter(|_| use_stubs) {
            let edge = |s: f64, side: f64| {
                let i = line.at.partition_point(|&a| a < s).min(line.at.len() - 1);
                if side > 0. {
                    hi[i]
                } else {
                    -lo[i]
                }
            };
            // The side roads' widths are read off their own returns (the cloud holds the stage road's): each stub's
            // way from the line, and the 8.5 m its sections reach about the run from the paved edge to it.
            let beside = match a.lidar.as_deref() {
                Some(dir) => {
                    let ways: Vec<Vec<[f64; 2]>> = g
                        .stubs
                        .iter()
                        .map(|st| {
                            let p = line.sample(st.s).0;
                            std::iter::once([p[0], p[1]]).chain(st.points.iter().copied()).collect()
                        })
                        .collect();
                    paved::Cloud::within(&laz_tiles(dir)?, cloud.area(), &lidar::Near::new(&ways, 20.))?
                }
                None => paved::Cloud::empty(),
            };
            side_roads = osmroads::side_roads(&line, &g.ways, &g.stubs, &edge, Some(&beside));
        }
        if a.lidar.is_some() {
            cut_input = Some((cloud, [lo.clone(), hi.clone()]));
        }
        Some(build::Paved {
            width: lo.iter().zip(&hi).map(|(l, h)| h - l).collect(),
            shift: lo.iter().zip(&hi).map(|(l, h)| (l + h) / 2.).collect(),
        })
    } else {
        None
    };
    if let (Some(g), true) = (guide.as_ref().filter(|_| use_stubs), side_roads.is_empty() && paved.is_none()) {
        let edge = |s: f64, _: f64| line.width_at(s) / 2.;
        side_roads = osmroads::side_roads(&line, &g.ways, &g.stubs, &edge, None);
    }
    let mut tracks: Vec<tracks::Track> = Vec::new();
    let yards = match a.yards.as_deref() {
        None | Some("off") => None,
        Some("osm") => {
            let stage: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
            let ways = osm::fetch_highways(&cache, &stage)?;
            let areas = osm::fetch_areas(&cache, &stage)?;
            let mut y = yards::Yards::new(&ways, &areas, &stage);
            say!("yards: {} track and drive strips, {} areas within {} m of the road", y.strips, y.areas, yards::REACH);
            if let Some(dir) = a.picc.as_deref() {
                y.drives =
                    yards::entrance_drives(&crate::picc::entrances(dir)?, &|p| yards::distance(&stage, p) <= 30.);
                say!("yards: {} paved drives between the survey's entrance lines", y.drives.len());
            }
            if a.ground_detail.is_some() {
                let skip: Vec<i64> = side_roads.iter().map(|r| r.way).collect();
                // The paved edge's offset from the line, as the side roads take it.
                let edge = |s: f64, side: f64| match &paved {
                    Some(p) => {
                        let i = line.at.partition_point(|&a| a < s).min(line.at.len() - 1);
                        p.width[i] / 2. + side * p.shift[i]
                    }
                    None => line.width_at(s) / 2.,
                };
                tracks = tracks::select(&ways, &skip, &line, &edge);
                for t in &tracks {
                    let s = rbr_btb_writer::road::project(&line, [t.points[0][0], t.points[0][1], 0.]).0;
                    say!(
                        "tracks: way {} {:?} at route {:.0} m, {:.1} m wide, {} m long",
                        t.way,
                        t.kind,
                        lo + s,
                        t.width,
                        t.points.len()
                    );
                }
                let metres: usize = tracks.iter().map(|t| t.points.len()).sum();
                say!("tracks: {} unpaved runs, {metres} m, drawn within {} m of the road", tracks.len(), tracks::REACH);
            }
            Some(y)
        }
        Some(other) => return Err(format!("--yards: osm or off, not {other}")),
    };
    let landuse = match (&a.ground_class, a.ground_detail.is_some()) {
        (Some(_), true) => {
            let stage: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
            let land = osm::fetch_landuse(&cache, &stage, 140.)?;
            say!("landuse: {} zones within 140 m of the road", land.rings().count());
            Some(land)
        }
        (Some(_), false) => return Err("--ground-class needs --ground-detail".into()),
        _ => None,
    };
    let bridges = bridge::find(&line, &ground);
    let bridges = match &a.lidar {
        Some(dir) => measure(bridges, &line, &ground, dir)?,
        None => bridges,
    };
    for b in &bridges {
        let (s0, s1) = b.along(&line);
        say!(
            "bridge at route {:.0}-{:.0} m, deck up to {:.1} m over the ground, {:.1} m wide",
            lo + s0,
            lo + s1,
            b.depth,
            2. * b.half
        );
    }
    // Side roads off the bridges' decks; none where the deck's causeway would carry them.
    let before = side_roads.len();
    side_roads.retain(|r| {
        let s = rbr_btb_writer::road::project(&line, [r.points[0][0], r.points[0][1], 0.]).0;
        !bridges.iter().any(|b| {
            let (s0, s1) = b.along(&line);
            s > s0 - 8. && s < s1 + 8.
        })
    });
    for r in &side_roads {
        let s = rbr_btb_writer::road::project(&line, [r.points[0][0], r.points[0][1], 0.]).0;
        say!(
            "osm roads: side road at route {:.0} m: way {} {}, {:.1} m wide (shift {:+.1}), {} m long{}",
            lo + s,
            r.way,
            r.class,
            r.width,
            r.shift,
            r.points.len(),
            if r.crosses.is_some() { ", crosses the stage road" } else { "" }
        );
    }
    if guide.is_some() {
        say!(
            "osm roads: {} side roads drawn ({} branches, {} driveways; {} at bridges dropped), {} m",
            side_roads.len(),
            side_roads.iter().filter(|r| r.branch).count(),
            side_roads.iter().filter(|r| r.class == "service" && !r.branch && r.solid == 0).count(),
            before - side_roads.len(),
            side_roads.iter().map(|r| r.points.len()).sum::<usize>()
        );
    }
    let road = line.clone();
    let raised = |x: f64, y: f64| ground(x, y).map(|g| bridge::height(&bridges, x, y, g));
    let (raised, bare) = (profile::level(&road, &raised), profile::level(&road, &ground));
    // `--section-dump FILE` writes the road's cross-section every 2 m and stops: its width, the crossfall over its
    // middle 2 m (left over right) and each edge's height over that straight line (positive: a dished road).
    if let Some(out) = &a.section_dump {
        let mut text = String::from("route,width,crossfall,left,right\n");
        for k in 0..=(road.length() / 2.) as usize {
            let s = 2. * k as f64;
            let (p, t) = road.sample(s);
            let l = t[0].hypot(t[1]).max(1e-9);
            let at = |d: f64| bare(p[0] - t[1] / l * d, p[1] + t[0] / l * d);
            let half = road.width_at(s) / 2.;
            if let (Some(z), Some(l1), Some(r1), Some(le), Some(ri)) = (at(0.), at(1.), at(-1.), at(half), at(-half)) {
                let fall = (l1 - r1) / 2.;
                text += &format!(
                    "{:.0},{:.2},{fall:.3},{:.3},{:.3}\n",
                    lo + s,
                    2. * half,
                    le - z - fall * half,
                    ri - z + fall * half
                );
            }
        }
        std::fs::write(out, text).map_err(|e| format!("{}: {e}", out.display()))?;
        return Ok(());
    }
    // The verge cut from the LiDAR's ground returns; under a bridge's deck (the two grounds differ) there is none.
    // Rock faces in the cuttings, from the same returns (on with --lidar, `--rock off` skips; before the paint went dark it read as a smooth pale
    // wall; `--rock-dump FILE` writes the stations and stops).
    let rock = match &cut_input {
        Some((cloud, edges)) if a.rock.as_deref() != Some("off") => {
            let rock = crate::rock::Rock::new(&road, edges.clone(), cloud);
            if let Some(out) = &a.rock_dump {
                // (route metres, not `lo` + arc: the fitted line's arc ran 41 m short of the route by Chevron's 9.7 km)
                let mut text = String::from("route,side,top,steep,angle,face\n");
                for k in 0..rock.stations() {
                    let route = fitted_to_route(&full, &road, k as f64);
                    for (side, name) in ["left", "right"].into_iter().enumerate() {
                        let (top, steep, angle, face) = rock.section(side, k);
                        text += &format!("{route:.0},{name},{top:.2},{steep:.2},{angle:.0},{}\n", u8::from(face));
                    }
                }
                std::fs::write(out, text).map_err(|e| format!("{}: {e}", out.display()))?;
                return Ok(());
            }
            Some(rock)
        }
        _ => None,
    };
    let cut = match &cut_input {
        Some((cloud, edges)) if a.verge_cut.as_deref() != Some("off") => {
            let cut = ditch::Ditch::new(&road, edges.clone(), cloud, &bare);
            say!("verge cut from the LiDAR's ground returns, {} m past the paved edge", ditch::REACH);
            Some(cut)
        }
        _ => None,
    };
    let side_boxes: Vec<[f64; 4]> = side_roads.iter().map(|r| trees::bounds(&r.points)).collect();
    // The side roads' graded beds, in the terrain every part of the build stands on.
    let beds: Vec<crate::roadbed::Bed> =
        side_roads.iter().filter_map(|r| crate::roadbed::Bed::new(r, &road, &bare)).collect();
    // (a branch has no mouth on the stage road)
    let squares: Vec<crate::roadbed::Square> = side_roads
        .iter()
        .filter(|r| !r.branch)
        .filter_map(|r| {
            let bed = crate::roadbed::Bed::new(r, &road, &bare)?;
            let paved = crate::sideroads::Paved::new(r.points[0], &r.points, &borders, &road)?;
            Some(bed.square(&paved, &bare))
        })
        .collect();
    say!(
        "side roads: {} of {} beds and {} junctions' surveyed grounds graded into the terrain",
        beds.len(),
        side_roads.len(),
        squares.len()
    );
    let with_cut = |base: &(dyn Fn(f64, f64) -> Option<f64> + Sync), x: f64, y: f64, deck: bool| {
        let z = base(x, y)?;
        let z = beds.iter().fold(z, |z, b| b.level(x, y, z));
        let z = squares.iter().fold(z, |z, q| q.level(x, y, z));
        Some(match &cut {
            Some(c) if !deck || bare(x, y).is_some_and(|b| (z - b).abs() <= 0.02) => {
                let cut = c.at(x, y);
                // A side road's stub rides on the ground: the cut fades in over 2 m from its edge.
                let gate =
                    |r: &osmroads::SideRoad| ((trees::distance_to(&r.points, x, y) - r.width / 2.) / 2.).clamp(0., 1.);
                // (a road whose box lies over its fade's 2 m away gates nothing: not measured)
                let near = |(r, b): &(&osmroads::SideRoad, &[f64; 4])| !trees::outside(**b, x, y, r.width / 2. + 2.);
                let gates = side_roads.iter().zip(&side_boxes).filter(near).map(|(r, _)| gate(r));
                // Nor on a junction's graded ground: the LiDAR's banks and hedge feet under the surveyed paved
                // ground stood on it as dunes of asphalt (Theux route 1850 m, the user's note 16: "doesn't look
                // natural"; gone with `--verge-cut off`).
                let graded = squares.iter().map(|q| 1. - q.share(x, y));
                z + if cut == 0. { 0. } else { cut * gates.chain(graded).fold(1., f64::min) }
            }
            _ => z,
        })
    };
    let verge_cut = cut.is_some();
    let pavement_spec = {
        let edge = match a.road_edge.as_deref() {
            None | Some("on") => true,
            Some("off") => false,
            Some(other) => return Err(format!("--road-edge: on or off, not {other}")),
        };
        let rough = match a.road_rough.as_deref() {
            None => Some(pavement::ROUGH),
            Some("off") => None,
            Some(v) => Some(v.parse::<f64>().map_err(|_| format!("--road-rough: an index in m/km or off, not {v}"))?),
        };
        // The LiDAR's drop from the paved edge to the verge, per point of the line: the terrain's own fall over the
        // first 0.25 m plus the returns' height under it.
        let drop = match (&cut, &cut_input) {
            (Some(c), Some((_, [lo, hi]))) if edge => {
                let measure = |left: bool| -> Vec<f64> {
                    (0..road.points.len())
                        .map(|k| {
                            let (a, b) =
                                (road.points[k.saturating_sub(1)], road.points[(k + 1).min(road.points.len() - 1)]);
                            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                            let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                            let (e, out) = if left { (hi[k], 1.) } else { (lo[k], -1.) };
                            let at = |u: f64| {
                                let t = e + out * u;
                                bare(road.points[k][0] + n[0] * t, road.points[k][1] + n[1] * t)
                            };
                            match (at(0.), at(0.25), c.edge_lower(left, road.at[k])) {
                                (Some(z0), Some(z1), Some(lower)) => z0 - z1 + lower,
                                _ => f64::NAN,
                            }
                        })
                        .collect()
                };
                let both = [measure(true), measure(false)];
                let mut known: Vec<f64> = both.iter().flatten().copied().filter(|d| !d.is_nan()).collect();
                known.sort_by(f64::total_cmp);
                let q = |f: f64| known.get(((known.len().max(1) - 1) as f64 * f) as usize).copied().unwrap_or(f64::NAN);
                say!(
                    "road edge: the LiDAR's drop to the verge found at {} of {} edges, p10/p50/p90 {:.1}/{:.1}/{:.1} cm",
                    known.len(),
                    both[0].len() * 2,
                    q(0.1) * 100.,
                    q(0.5) * 100.,
                    q(0.9) * 100.
                );
                Some(both)
            }
            _ => None,
        };
        (edge || rough.is_some()).then_some(pavement::Spec { edge, rough, drop })
    };
    let has_bridges = !bridges.is_empty();
    let (bare_cut, ground_cut) =
        (|x: f64, y: f64| with_cut(&bare, x, y, false), |x: f64, y: f64| with_cut(&raised, x, y, has_bridges));
    let (bare, ground) = (bare_cut, ground_cut);

    let stem = route.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "route".into());
    let name = a.name.unwrap_or_else(|| format!("TM_{stem}"));
    let out = a.out.or_else(rbr_btb::player::tracks).ok_or("--out required without a player folder")?;
    let middle = wgs[wgs.len() / 2];
    let image = |corner: [f64; 2], side: f64, pixels: u32| match ortho::load(&cache, corner[0], corner[1], side, pixels)
    {
        Ok((w, h, mut rgba)) => {
            ortho::fill_blank(&mut rgba);
            ortho::despeckle(w, h, &mut rgba, side / f64::from(pixels), 12.);
            Some((w, h, rgba))
        }
        Err(error) => {
            say!("ortho {:.0},{:.0}: {error}; flat ground there", corner[0], corner[1]);
            None
        }
    };
    let models = match (&a.trees, &a.tree_models) {
        (Some(_), Some(dir)) => {
            let tree_set = a.tree_set.as_deref().map(|m| treeset::TreeSet::load(m, dir)).transpose()?;
            let mut models =
                treeset::Models::load(dir, &cache.join("trees"), tree_set, a.near_detail, a.near_mesh, &|m| {
                    say!("{m}")
                })?;
            if let Some(dir) = &a.hedge_sections {
                models.use_hedges(crate::hedgeset::HedgeSet::load(dir, &|m| say!("{m}"))?);
            }
            Some(models)
        }
        (Some(_), None) => return Err("--trees needs --tree-models DIR".into()),
        _ => None,
    };
    let mut placements = match &a.trees {
        Some(file) => {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
            treeset::read_placements(&text)?
        }
        None => Vec::new(),
    };
    {
        let (kinded, turned) = treeset::conifers_in_stands(std::mem::take(&mut placements));
        let stay = kinded.iter().filter(|t| t.kind == trees::Kind::Conifer).count();
        say!("conifers: {stay} in conifer stands, {turned} outside one are broadleaves");
        placements = kinded;
    }
    {
        let plan: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
        let side = |e, n| crate::poles::side_of(&plan, e, n);
        let (merged, clumps, absorbed) = crate::solitary::merge(std::mem::take(&mut placements), &side);
        say!("solitary crowns: {clumps} lone crowns took {absorbed} fill crowns round them");
        placements = merged;
    }
    match a.understorey.as_deref() {
        None | Some("on") => {
            let plan: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
            let seeded = understorey::fill(&placements, &plan);
            say!("understorey: {} shrubs seeded under the woods' crowns", seeded.len());
            placements.extend(seeded);
        }
        Some("off") => {}
        Some(other) => return Err(format!("--understorey: on or off, not {other}")),
    }
    {
        let plan: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
        let (kept, lone, bank) = crate::shrubs::tidy(std::mem::take(&mut placements), &plan, &bare);
        say!("shrubs: {lone} lone low shrubs in the open dropped, {bank} fill shrubs on steep banks thinned out");
        placements = kept;
    }
    let (verge_grass, verge_strips) = match a.verge_grass.as_deref() {
        None | Some("on") => (true, true),
        Some("tufts") => (true, false),
        Some("off") => (false, false),
        Some(other) => return Err(format!("--verge-grass: on, tufts or off, not {other}")),
    };
    let rally_figures = match a.rally_people.as_deref() {
        None | Some("mesh") => false,
        Some("figures") => true,
        Some(other) => return Err(format!("--rally-people: mesh or figures, not {other}")),
    };
    let overhead = match &a.poles {
        Some(file) => {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
            Some(poles::from_json(&text)?)
        }
        None => None,
    };
    let mut v2 = crate::edits::Counts::default();
    let edits = match a.edits.is_empty() {
        true => None,
        false => {
            let files = rbr_stage_edits::Edits::files(&a.edits)?;
            let (merged, warnings) = rbr_stage_edits::Edits::load_many(&a.edits)?;
            v2.warnings.extend(warnings);
            Some((files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join(", "), merged))
        }
    };
    // The rally day's furniture every stage gets (`rallyauto`), as edits of its own beside the files'.
    let edits = match a.rally_furniture.as_deref() {
        None | Some("off") => edits,
        Some("auto") => {
            let (files, mut merged) = edits.unwrap_or_else(|| ("rally furniture".into(), Default::default()));
            let mut auto = crate::rallyauto::junctions(&side_roads, &merged);
            let ends = rally_ends(a.rally_ends.as_deref())?;
            let half = paved_half(paved.as_ref(), &line);
            let controls =
                crate::rallyauto::controls(&line, &half, ends[0].then_some(start), ends[1].then_some(finish));
            auto.props.extend(controls.props);
            auto.fences.extend(controls.fences);
            say!(
                "rally furniture: {} side roads closed with a tape ({} left to the edits' own), {} props and {} tapes added",
                auto.closed,
                auto.hand,
                auto.props.len(),
                auto.fences.len()
            );
            merged.props.extend(auto.props);
            merged.fences.extend(auto.fences);
            Some((files, merged))
        }
        Some(other) => return Err(format!("--rally-furniture: auto or off, not {other}")),
    };
    let mut building_dump = Vec::new();
    let building_set = match a.buildings.as_deref() {
        None | Some("off") => None,
        Some(mode @ ("osm" | "osm+lidar")) => {
            let dir = a.lidar.as_deref().ok_or("--buildings needs --lidar DIR")?;
            let set = make_buildings(
                &line,
                &paved_half(paved.as_ref(), &line),
                &bare,
                &image,
                &cache,
                dir,
                a.building_reach.unwrap_or(200.),
                a.near_res.unwrap_or(0.5),
                mode == "osm+lidar",
                edits.as_ref().map(|(_, e)| e),
                &mut v2,
                &mut building_dump,
                a.surf_ground.is_some(),
                a.building_detail,
            )?;
            let before = placements.len();
            placements.retain(|t| !buildings::covers(&set.footprints, t.e, t.n, 1.5));
            say!("{} trees and shrubs inside a footprint dropped", before - placements.len());
            Some(set)
        }
        Some(other) => return Err(format!("--buildings: osm, osm+lidar or off, not {other}")),
    };
    // Nothing stands on a side road or a track. Again after the hedges are in (`shrubs_only`): OSM's, the survey's and
    // the hand rows run across every drive and track mouth as mapped, where the real hedge has its opening.
    let off_roads = |placements: &mut Vec<trees::TreePlacement>, shrubs_only: bool| {
        let roads = side_roads.iter().map(|r| (r.points.as_slice(), r.width / 2. + 1.5));
        let ways: Vec<_> = roads
            .chain(tracks.iter().map(|t| (t.points.as_slice(), t.width / 2. + 1.)))
            .map(|(points, reach)| (points, reach, trees::bounds(points)))
            .collect();
        let before = placements.len();
        placements.retain(|t| {
            // (nor on a junction's surveyed asphalt: a tree stood in the square at Theux 4800)
            (shrubs_only && t.kind != trees::Kind::Shrub)
                || (ways.iter().all(|(points, reach, b)| {
                    trees::outside(*b, t.e, t.n, *reach) || trees::distance_to(points, t.e, t.n) > *reach
                }) && !squares.iter().any(|q| q.paved(t.e, t.n)))
        });
        before - placements.len()
    };
    if !side_roads.is_empty() || !tracks.is_empty() {
        say!("{} trees and shrubs on side roads and tracks dropped", off_roads(&mut placements, false));
    }
    let barrier_ways = match a.barriers.as_deref() {
        None | Some("off") => None,
        Some(source @ ("osm" | "osm+picc")) => {
            let plan: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
            let mut ways = osm::fetch_barriers(&cache, &plan)?;
            let road = trees::Nearest::new(&plan);
            ways.retain(|w| w.line.iter().any(|p| road.distance(p[0], p[1]) <= osm::BARRIER_REACH));
            let count = |k: osm::Barrier| ways.iter().filter(|w| w.kind == k).count();
            let near = |w: &osm::Way| w.line.iter().any(|p| road.distance(p[0], p[1]) <= 15.);
            say!(
                "barriers: {} OSM ways within {:.0} m ({} near the road): {} walls, {} retaining, {} city walls, {} fences, {} hedges, {} guard rails",
                ways.len(),
                osm::BARRIER_REACH,
                ways.iter().filter(|w| near(w)).count(),
                count(osm::Barrier::Wall),
                count(osm::Barrier::RetainingWall),
                count(osm::Barrier::CityWall),
                count(osm::Barrier::Fence),
                count(osm::Barrier::Hedge),
                count(osm::Barrier::GuardRail)
            );
            let dropped = barriers::drop_shrubs(&mut placements, &mut ways);
            let wanted = |e: f64, n: f64| {
                let d = road.distance(e, n);
                (3. ..=60.).contains(&d)
            };
            let filled = barriers::fill_hedges(&mut placements, &ways, &bare, &wanted);
            say!("barriers: {dropped} shrubs on walls and fences dropped, {filled} shrubs filled along hedges");
            // Before the survey's rows: a PICC hedge line on the same hedge still stands (only the OSM way is named).
            if let Some((_, e)) = edits.as_ref().filter(|(_, e)| !e.remove_osm.is_empty()) {
                let (gone, shrubs) = barriers::drop_hedges(&mut placements, &mut ways, &e.remove_osm);
                say!("edits: {gone} of {} named OSM hedge ways dropped with {shrubs} shrubs", e.remove_osm.len());
            }
            if source == "osm+picc" {
                let dir = a.picc.as_ref().ok_or("--barriers osm+picc needs --picc DIR")?;
                let picc = crate::picc::read(dir)?;
                let (taken, stood) = barriers::stand_hedges(&mut placements, &picc.hedges, &bare, &wanted);
                say!(
                    "barriers: {} PICC hedge lines stand as rows, {stood} shrubs for the {taken} about them",
                    picc.hedges.len()
                );
                let surveyed = crate::picc::barrier_ways(&picc, &ways, &|e, n| road.distance(e, n), PICC_REACH);
                say!(
                    "barriers: {} PICC fence and wall stretches within {PICC_REACH:.0} m added (their shrubs stay)",
                    surveyed.len()
                );
                ways.extend(surveyed);
            }
            let crossings: Vec<(&[[f64; 2]], f64)> = side_roads
                .iter()
                .map(|r| (r.points.as_slice(), r.width / 2.))
                .chain(tracks.iter().map(|t| (t.points.as_slice(), t.width / 2.)))
                .chain(yards.iter().flat_map(|y| y.drives.iter().map(|(l, half)| (l.as_slice(), *half))))
                .collect();
            let (ways, opened) = barriers::open_at(ways, &crossings);
            say!("barriers: {opened} openings where side roads and tracks cross walls, fences and hedges");
            Some(ways)
        }
        Some(other) => return Err(format!("--barriers: osm, osm+picc or off, not {other}")),
    };
    {
        // The paved edge from the line: half the strip's width and its offset (as the build's `clearance`).
        let lane: Vec<bool> =
            paved.as_ref().map_or_else(Vec::new, |p| p.width.iter().map(|w| *w < crate::clearing::LANE).collect());
        let (kept, c) = crate::clearing::clear_lanes(
            std::mem::take(&mut placements),
            &line,
            &paved_half(paved.as_ref(), &line),
            &lane,
        );
        say!(
            "verge: shrubs {} narrowed, {} moved out or back, {} cut low, {} dropped to keep their cards {} m off the paved edge; trees {} crowns cut, {} moved, {} dropped; {} fill shrubs under LiDAR crowns within {} m left out",
            c.shrubs_trimmed, c.shrubs_moved, c.shrubs_lowered, c.shrubs_dropped, crate::clearing::SHRUB_GAP,
            c.trees_trimmed, c.trees_moved, c.trees_dropped, c.fill_dropped, crate::clearing::EDGE_REACH
        );
        placements = kept;
    }
    // Faces the survey of the video shows bare (`--rock-bare 9640-9710,...`, route metres): no shrubs on them, nor trees on
    // their steep middle. Elsewhere the vegetation stays and the rock is painted under it.
    if let (Some(rock), Some(list)) = (&rock, &a.rock_bare) {
        let bare: Vec<(f64, f64)> = list
            .split(',')
            .filter_map(|r| r.split_once('-').and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?))))
            .map(|(x, y)| (to_arc(x), to_arc(y)))
            .collect();
        let before = placements.len();
        placements.retain(|t| {
            let limit = if t.kind == trees::Kind::Shrub { 0.05 } else { 0.8 };
            rock.at(t.e, t.n).is_none_or(|(s, w)| w < limit || !bare.iter().any(|&(x, y)| (x..=y).contains(&s)))
        });
        say!("rock faces: {} shrubs and trees on the bare faces dropped", before - placements.len());
    }
    // Hand edits: additions (trees, hedges' shrubs) first so the entries and the removal discs match every placed
    // tree and shrub whatever its source; the ground cover is seeded after the discs, as before.
    let (mut trees_dropped, mut shrubs_dropped) = (0, 0);
    let mut felled = Vec::new();
    if let Some((_, e)) = &edits {
        let before = placements.clone();
        crate::edits::apply_trees(&mut placements, e, &|e, n| bare(e, n), &mut v2);
        (trees_dropped, shrubs_dropped) = crate::edits::drop_trees(&mut placements, e, &mut v2.warnings);
        felled = crate::edits::felled(before, &placements);
        say!("edits: {} trees taken away; where they stood in a wood the ground stays its floor", felled.len());
        if !e.covers.is_empty() {
            // Ground cover keeps the shrubs' clearances from the line and the paved edge.
            let seeded = crate::cover::seed(&e.covers, &|e, n| bare(e, n));
            let (kept, _) = crate::clearing::clear(seeded, &line, &paved_half(paved.as_ref(), &line));
            say!("edits: {} ground cover shrubs from {} entries", kept.len(), e.covers.len());
            placements.extend(kept);
        }
    }
    if !side_roads.is_empty() || !tracks.is_empty() {
        say!("{} hedge shrubs across side roads and tracks dropped", off_roads(&mut placements, true));
    }
    // The watched corners and stretches (`rallyauto::corners`, `stretches`) once the hedges and shrubs stand: a verge a
    // hedge screens is not watched.
    let mut edits = edits;
    if let (Some("auto"), Some((_, merged))) = (a.rally_furniture.as_deref(), edits.as_mut()) {
        let mut tall: std::collections::HashMap<[i64; 2], Vec<[f64; 3]>> = Default::default();
        let cell = |e: f64, n: f64| [(e / 4.).floor() as i64, (n / 4.).floor() as i64];
        for t in placements.iter().filter(|t| t.kind == trees::Kind::Shrub && t.height >= 1.3) {
            tall.entry(cell(t.e, t.n)).or_default().push([t.e, t.n, t.crown_radius.max(0.5)]);
        }
        let screened = |e: f64, n: f64| {
            let c = cell(e, n);
            (-1..=1)
                .flat_map(|i| (-1..=1).map(move |j| [c[0] + i, c[1] + j]))
                .any(|c| tall.get(&c).is_some_and(|l| l.iter().any(|p| (p[0] - e).hypot(p[1] - n) < p[2])))
        };
        let ends = rally_ends(a.rally_ends.as_deref())?;
        let half = paved_half(paved.as_ref(), &line);
        let (start, finish) = (ends[0].then_some(start), ends[1].then_some(finish));
        let mut corners = crate::rallyauto::corners(&line, &half, start, finish, merged, &screened);
        // No straw on a side road, its junction's surveyed paved ground or a yard (Theux 4815, Chevron 1280).
        let mouths: Vec<_> = side_roads
            .iter()
            .filter(|r| !r.branch)
            .filter_map(|r| crate::sideroads::Paved::new(r.points[0], &r.points, &borders, &road))
            .collect();
        let paved_at = |p: [f64; 2]| {
            osmroads::beside(&side_roads, p, 0.) != p
                || mouths.iter().any(|m| m.covers(p[0], p[1]))
                || yards.as_ref().is_some_and(|y| y.surface(p).is_some())
        };
        corners.props.retain(|p| {
            let bale = matches!(&p.kind, rbr_stage_edits::Kind::Model { id, .. } if id == "rally/bale_square");
            // Its middle and a ring 1.3 m round it (a bale is 2.4 x 1.2 m).
            let ring = (0..8).map(|k| f64::from(k) * std::f64::consts::FRAC_PI_4);
            !bale
                || !std::iter::once([p.e, p.n])
                    .chain(ring.map(|a| [p.e + 1.3 * a.cos(), p.n + 1.3 * a.sin()]))
                    .any(paved_at)
        });
        merged.props.extend(corners.props);
        merged.fences.extend(corners.fences);
        let ending = crate::rallyauto::finish_watch(&line, &half, finish, &screened);
        merged.props.extend(ending.props);
        merged.fences.extend(ending.fences);
        let watched = crate::rallyauto::stretches(&line, &half, start, finish, merged, &screened);
        // Where any crowd stands (these, the start's, the junctions', the hand-placed) the undergrowth is trodden
        // down: the seeded shrubs and the LiDAR's low ones.
        let crowd = |p: &&rbr_stage_edits::Prop| matches!(&p.kind, rbr_stage_edits::Kind::Model { id, .. } if id.starts_with("rally/crowd_"));
        let people: Vec<_> = merged.props.iter().chain(&watched.props).filter(crowd).cloned().collect();
        let before = placements.len();
        placements.retain(|t| {
            let low = matches!(t.source, trees::Source::Understorey | trees::Source::Scatter) || t.height < 1.;
            !(t.kind == trees::Kind::Shrub && low && crate::rallyauto::trodden(&people, [t.e, t.n]))
        });
        say!(
            "rally furniture: {} corners, {} stretches and {} finish watched, {} shrubs trodden down",
            corners.closed,
            watched.closed,
            ending.closed,
            before - placements.len()
        );
        merged.props.extend(watched.props);
        merged.fences.extend(watched.fences);
    }
    for w in &v2.warnings {
        say!("{w}");
    }
    let applied = edits.as_ref().map(|(path, e)| crate::edits::Applied {
        edits: e,
        file: path.clone(),
        trees: trees_dropped,
        shrubs: shrubs_dropped,
        v2,
    });
    // The edits' library models, from the props index (opened below, once the props are known).
    let mut road_look = match (&a.road_look, &a.road_texture) {
        (Some(path), Some(_)) => Some(crate::look::Look::load(path)?),
        (Some(_), None) => return Err("--road-look needs --road-texture".into()),
        _ => None,
    };
    // With --full-stage the piece takes the full stage's driveline `s` for its sheets and labels: this piece's first
    // point lies at `s_lo` on it (`tm-build.json` `s_offset`). The hand lists are route metres either way, converted on
    // the piece's own line below.
    let s_lo = match &a.full_stage {
        Some(dir) => {
            let full = crate::authoring::Driveline::load(dir)?;
            let p = line.points[0];
            let (s, off) = full.project(p[0], p[1], [f64::MIN, f64::MAX]).ok_or("--full-stage: no driveline")?;
            if off > 5. {
                say!("warning: --full-stage: this piece's first point is {off:.1} m from the full stage's driveline");
            }
            say!("full stage: this piece's line starts at the driveline's s {s:.1} m");
            Some(s)
        }
        None => None,
    };
    // The hand lists' ranges on this cut (`input.start`): the build reads them as arcs from its start.
    let list_origin = start;
    let s_offset = s_lo.map(|s| s + (start - margins[0]).max(0.));
    let mut gutters = a.gutters.as_deref().map(crate::gutters::load).transpose()?;
    // The road look's gutters and guard rails join the files'.
    if let Some(look) = road_look.as_mut().filter(|l| !l.gutters.is_empty()) {
        gutters.get_or_insert_with(Vec::new).append(&mut look.gutters);
    }
    let props_input = match a.props.as_deref() {
        None | Some("off") => None,
        Some(source) => {
            let plan: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
            let mut nodes = osm::fetch_furniture(&cache, &plan)?;
            let road = trees::Nearest::new(&plan);
            nodes.retain(|n| road.distance(n.e, n.n) <= osm::NODE_REACH);
            let mut hand = props::Input::default();
            if source != "osm" {
                let text = std::fs::read_to_string(source).map_err(|e| format!("{source}: {e}"))?;
                let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{source}: {e}"))?;
                hand = {
                    let (parsed, warnings) = props::parse(&json)?;
                    for w in warnings {
                        say!("warning: {w}");
                    }
                    parsed
                };
                // Route metres to arcs of this cut's fitted line (which the build matches against); keep what the cut covers.
                hand.chevrons.retain(|c| (lo..=hi).contains(&c.0));
                hand.listed.retain(|l| (lo..=hi).contains(&l.s));
                hand.chevrons.iter_mut().for_each(|c| c.0 = to_arc(c.0));
                hand.listed.iter_mut().for_each(|l| l.s = to_arc(l.s));
            }
            say!(
                "props: {} OSM nodes within {:.0} m, {} chevron boards and {} other items listed",
                nodes.len(),
                osm::NODE_REACH,
                hand.chevrons.len(),
                hand.listed.len()
            );
            Some(props::Input { nodes, ..hand })
        }
    };
    // The props index is the opt-in: it opens whenever props are drawn (not only for the edits' model props).
    // Hand-listed log stacks and marker posts take the fit models when it has them, the listed rails and wooden
    // poles their textures, and the `signs-be` folder beside the index its faces. Without the index everything
    // stays procedural and the build is byte-identical. Edits model props still need the index: they fail hard.
    let model_placed = edits.as_ref().map(|(_, e)| crate::edits::models(e)).unwrap_or_default();
    let model_library = match model_placed.is_empty() && props_input.is_none() {
        true => None,
        false => {
            let path = crate::propmodel::index_path(a.props_index.as_deref(), a.tree_models.as_deref());
            match (path, model_placed.is_empty()) {
                (Ok(path), _) => match crate::propmodel::Models::open(&path) {
                    Ok(models) => Some(models),
                    Err(e) if model_placed.is_empty() => {
                        say!("warning: {e}; procedural props and lines");
                        None
                    }
                    Err(e) => return Err(e),
                },
                (Err(e), false) => return Err(e),
                (Err(e), true) => {
                    say!("warning: {e}; procedural props and lines");
                    None
                }
            }
        }
    };
    // Belgian sign faces: explicit `--sign-faces` DIR or `$RBR_SIGNS_BE` always, else the `signs-be` folder beside
    // the index (so faces stay off without the opt-in and the default build is byte-identical).
    let faces_dir =
        a.sign_faces.clone().or_else(|| std::env::var_os("RBR_SIGNS_BE").map(PathBuf::from)).or_else(|| {
            model_library.as_ref().and(a.tree_models.as_deref().and_then(Path::parent).map(|p| p.join("signs-be")))
        });
    let sign_faces = match faces_dir {
        None => None,
        Some(dir) if dir.is_dir() => Some(SignFaces::load(&dir)?),
        Some(dir) if a.sign_faces.is_some() => {
            return Err(format!("{}: no sign faces (see notes/track-maker.md)", dir.display()));
        }
        Some(_) => None,
    };
    let mut rails = match &a.guardrails {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            barriers::rails_from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => Vec::new(),
    };
    if let Some(look) = road_look.as_mut() {
        rails.append(&mut look.rails);
    }
    let mut fences = match &a.fences {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            barriers::fences_from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => Vec::new(),
    };
    // Route metres to arcs of this cut's fitted line (which the build matches against); keep what the cut covers.
    hand_lists_to_arc(&to_arc, lo, hi, &mut rails, &mut fences, gutters.as_mut(), road_look.as_mut());
    let input = Input {
        line,
        paved,
        start,
        finish,
        ground: &ground,
        bridges: &bridges,
        bare: Some(&bare),
        far_ground: far.is_some().then_some(&far_ground),
        ground_image: a.ortho.unwrap_or(true).then_some((&image as build::GroundImage, ortho::CREDIT)),
        ground_grade: Some(ortho::november),
        far_grade: Some(ortho::november_far),
        air,
        grass_fx: a.grass_fx.as_deref(),
        ground_class: a.ground_class.as_deref(),
        landuse: landuse.as_ref(),
        road_texture: a.road_texture.as_deref(),
        road_look: road_look.as_ref().map(|l| (l, list_origin)),
        gutters: gutters.as_deref().map(|g| (g, list_origin)),
        pavement: pavement_spec.as_ref(),
        ground_detail: a.ground_detail.as_deref(),
        woods_detail: a.woods_detail.as_deref(),
        surf_ground: a.surf_ground.as_deref(),
        surf_woods: a.surf_woods.as_deref(),
        ground_material: a.ground_material,
        tuft_cards: a.tuft_cards.as_deref(),
        mud_detail: a.mud_detail.as_deref(),
        rock: rock.as_ref(),
        trees: models.as_ref().map(|m| (placements.as_slice(), m)),
        felled: &felled,
        poles: overhead.as_ref(),
        buildings: building_set.as_ref(),
        building_dump: Some(&building_dump),
        barriers: barrier_ways.as_deref(),
        rails: &rails,
        fences: &fences,
        props: props_input.as_ref(),
        edits: applied.as_ref(),
        s_offset,
        model_props: model_library.as_ref().map(|m| (m, model_placed.as_slice())),
        sign_faces: sign_faces.as_ref(),
        rally_art: a.rally_art.as_deref(),
        side_roads: &side_roads,
        borders: &borders,
        yards: yards.as_ref(),
        tracks: &tracks,
        verge_grass,
        verge_strips,
        rally_figures,
        title: a.title.unwrap_or_else(|| format!("{stem} {from_km:.2}-{to_km:.2} km")),
        source: format!("{} km {from_km}-{to_km}; terrain {terrain} z{zoom}; width {width} m", route.display()),
        country: Some("BE"),
        place: Some([middle[1], middle[0]]),
        near_mesh: a.near_mesh,
        lod_reach: match a.lod_reach.as_deref().map(str::parse::<f64>) {
            None => 1.,
            Some(Ok(v)) if (1. ..=3.).contains(&v) => v,
            Some(_) => return Err("--lod-reach: a factor from 1 to 3".into()),
        },
        far_trees: a.far_trees,
        bank_props: a.bank_props,
        tree_scatter: a.tree_scatter,
    };
    let control = Control::new(|line: &str| say!("{line}"), Arc::new(AtomicBool::new(false)));
    let options = Options {
        replace: a.replace,
        control,
        vista_half_width: vista,
        near_per_pixel: a.near_res.unwrap_or(0.5),
        detail_half_width: if verge_cut { ditch::DETAIL } else { 0. },
        dump_objects: a.objects.is_some(),
        margins,
        ..Options::new(out, name)
    };
    let report = build::build(&input, &options)?;
    if let Some(file) = &a.objects {
        let objects = report.objects.as_ref().expect("--objects: the build owes its dump");
        crate::authoring::write_objects(file, objects)?;
    }
    println!("{report:?}");
    Ok(())
}

/// The stage's colour grade from the `--air-*` flags (`build::Air`): `None` without them, leaving the stage's
/// files byte-identical. The tint is three spaced-comma floats (the reader takes `0,0,1` as decimal commas);
/// the look-up table a 32 x 256 RGBA PNG (checked when the stage is written).
fn air_grade(a: &BuildArgs) -> Result<Option<build::Air>, String> {
    let sun_tint = a
        .air_sun_tint
        .as_deref()
        .map(|t| match &t.split(',').map(str::trim).collect::<Vec<_>>()[..] {
            [r, g, b] => match (r.parse::<f32>(), g.parse::<f32>(), b.parse::<f32>()) {
                (Ok(r), Ok(g), Ok(b)) => Ok([r, g, b]),
                _ => Err(format!("--air-sun-tint: three floats, not {t}")),
            },
            _ => Err(format!("--air-sun-tint: three floats, not {t}")),
        })
        .transpose()?;
    let grade =
        a.air_grade.as_deref().map(|p| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))).transpose()?;
    if let Some(clouds) =
        a.air_clouds.as_deref().filter(|c| !["clear", "dimpled", "partly", "broken", "heavy"].contains(c))
    {
        return Err(format!("--air-clouds: clear, dimpled, partly, broken or heavy, not {clouds}"));
    }
    let hour = |c: &str| {
        c.split_once(':')
            .is_some_and(|(h, m)| h.parse::<u32>().is_ok_and(|h| h < 24) && m.parse::<u32>().is_ok_and(|m| m < 60))
    };
    if let Some(clock) = a.air_clock.as_deref().filter(|c| !hour(c)) {
        return Err(format!("--air-clock: HH:MM, not {clock}"));
    }
    let day = a.air_day.map(|d| d as u32).filter(|d| (1..=365).contains(d));
    if a.air_day.is_some() && day.is_none() {
        return Err("--air-day: a day of the year, 1 to 365".to_owned());
    }
    let air = a.air_saturation.is_some()
        || a.air_exposure.is_some()
        || sun_tint.is_some()
        || grade.is_some()
        || a.air_sun_stops.is_some()
        || a.air_sky_tint.is_some()
        || a.air_clouds.is_some()
        || a.air_clock.is_some()
        || day.is_some();
    Ok(air.then(|| build::Air {
        saturation: a.air_saturation.map(|v| v as f32),
        exposure: a.air_exposure.map(|v| v as f32),
        sun_tint,
        sun_stops: a.air_sun_stops.map(|v| v as f32),
        sky_tint: a.air_sky_tint.map(|v| v as f32),
        clouds: a.air_clouds.clone(),
        clock: a.air_clock.clone(),
        day,
        grade,
    }))
}

/// The paved edge's distance from each line point, metres: half the LiDAR strip's width and its offset (the farther edge), or
/// half the line's width without a strip.
fn paved_half(paved: Option<&build::Paved>, line: &Line) -> Vec<f64> {
    match paved {
        Some(p) => p.width.iter().zip(&p.shift).map(|(w, s)| w / 2. + s.abs()).collect(),
        None => line.width.iter().map(|w| w / 2.).collect(),
    }
}

/// OSM's buildings within `reach` of the line with the point cloud's heights and roofs and the imagery's roof colour.
#[allow(clippy::too_many_arguments)]
fn make_buildings(
    line: &Line,
    half: &[f64],
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    image: build::GroundImage,
    cache: &Path,
    lidar_dir: &Path,
    reach: f64,
    near: f64,
    from_lidar: bool,
    edits: Option<&rbr_stage_edits::Edits>,
    counts: &mut crate::edits::Counts,
    dump: &mut Vec<serde_json::Value>,
    surf: bool,
    detail: bool,
) -> Result<buildings::Set, String> {
    let plan: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
    let (mut footprints, skipped) = osm::fetch(cache, &plan, reach)?;
    let road = trees::Nearest::new(&plan);
    footprints.retain(|f| {
        let (lo, hi) = f.ring.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| {
            ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
        });
        road.distance((lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.) <= reach
    });
    say!("buildings: {} OSM footprints within {reach:.0} m ({skipped} multipolygons skipped)", footprints.len());
    let tiles = laz_tiles(lidar_dir)?;
    let cloud = buildings::read_cloud(&tiles, &plan, reach, &footprints, &|m| say!("{m}"))?;
    say!("buildings: {} class 1 returns kept", cloud.roof_points());
    let extra = buildings::lidar_only(&cloud, &footprints, ground);
    say!(
        "buildings: {} class 1 clusters beyond 3 m of every OSM footprint (rectangles{})",
        extra.len(),
        if from_lidar { ", drawn" } else { ", not drawn" }
    );
    if from_lidar {
        footprints.extend(extra);
    }
    // Hand edits at the footprints: removed, moved and restyled buildings, added ones.
    let styles = edits.map(|e| crate::edits::apply_buildings(&mut footprints, e, counts)).unwrap_or_default();
    let tiles = std::cell::RefCell::new(std::collections::HashMap::<(i64, i64), Option<(u32, u32, Vec<u8>)>>::new());
    let colour = |ring: &[[f64; 2]]| {
        let c = ring.iter().fold([0.; 2], |c, p| [c[0] + p[0] / ring.len() as f64, c[1] + p[1] / ring.len() as f64]);
        let (corner, side, pixels) = build::near_tile(near, c[0], c[1]);
        let key = (corner[0] as i64, corner[1] as i64);
        let mut tiles = tiles.borrow_mut();
        if tiles.len() > 16 {
            tiles.clear();
        }
        let picture = tiles.entry(key).or_insert_with(|| image(corner, side, pixels));
        picture.as_ref().and_then(|(w, h, rgba)| buildings::mean_colour(ring, (*w, *h, rgba), corner, side))
    };
    let context = buildings::Context { line, half, ground, colour: &colour, styles: &styles, surf, detail };
    let set = buildings::make(&footprints, &cloud, &context);
    dump.extend(crate::authoring::building_objects(&footprints, &set));
    for f in footprints.iter().filter(|f| f.id <= crate::edits::ADDED_ID) {
        if !set.footprints.contains(&f.ring) {
            let c = f.ring.iter().fold([0.; 2], |c, p| [c[0] + p[0] / 4., c[1] + p[1] / 4.]);
            counts.warnings.push(format!(
                "edits: added building at {:.1}, {:.1} not drawn (too near the road, or no ground)",
                c[0], c[1]
            ));
        }
    }
    say!(
        "buildings: {} OSM and {} LiDAR-only drawn ({} gabled, {} flat, {} of default height, {} colliding); {} dropped for the road, {} without ground; ground offset (class 2 - stage) median {:+.2} m; {} triangles",
        set.osm, set.lidar_only, set.gabled, set.flat, set.defaulted, set.colliding, set.dropped_near_road, set.no_ground, set.ground_offset, set.drawn.len()
    );
    if set.detail {
        say!(
            "buildings: {} of {} tones in hand colours, {} taken in all",
            set.hand_tones,
            crate::wear::CAPACITY,
            set.tones.colours.len()
        );
    }
    for (id, d) in &set.dropped_ids {
        say!("buildings: {id} dropped, {d:+.1} m from the road's half width");
    }
    Ok(set)
}

/// The bridges as the class 10 returns in `dir` show them (`bridge::refine`); one the cloud does not show stays as found.
fn measure(
    bridges: Vec<bridge::Bridge>,
    line: &Line,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    dir: &Path,
) -> Result<Vec<bridge::Bridge>, String> {
    let tiles = laz_tiles(dir)?;
    let mut out = Vec::new();
    for b in bridges {
        let margin = 45. + b.half;
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &b.deck.points {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - margin);
                hi[k] = hi[k].max(p[k] + margin);
            }
        }
        let area = [lo[0], lo[1], hi[0], hi[1]];
        let mut points = Vec::new();
        for tile in &tiles {
            let t = lidar::bounds(tile)?;
            if t[0] < area[2] && t[2] > area[0] && t[1] < area[3] && t[3] > area[1] {
                let found = lidar::read(tile, area, |p| p.class == lidar::BRIDGE)?;
                points.extend(found.iter().map(|p| [p.e, p.n, f64::from(p.z)]));
            }
        }
        match bridge::refine(&b, line, ground, &points) {
            Some(r) => out.push(r),
            None => {
                say!("no deck in the point cloud near the bridge at {:.0} m; as found", b.along(line).0);
                out.push(b);
            }
        }
    }
    Ok(out)
}

/// The `.laz` and `.las` files of `dir`, sorted.
fn laz_tiles(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut tiles: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|f| f.ok().map(|f| f.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("laz") || e.eq_ignore_ascii_case("las")))
        .collect();
    tiles.sort();
    if tiles.is_empty() {
        return Err(format!("no .laz tiles in {}", dir.display()));
    }
    Ok(tiles)
}

fn trees_command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let a = parse(args)?;
    let route = a.route.ok_or("--route required")?;
    let (from_km, to_km) = (a.from.ok_or("--from required")?, a.to.ok_or("--to required")?);
    let (dir, out) = (a.lidar.ok_or("--lidar required")?, a.out.ok_or("--out required")?);
    let (half, road_half) = (a.half_width.unwrap_or(150.), a.road_half_width.unwrap_or(4.5));
    let (_, full) = read_route(&route, from_km, to_km, 4.5, a.smooth.unwrap_or(2.))?;
    let line: Vec<[f64; 2]> =
        cut_with_margin(&full, from_km, to_km, a.margin).points.iter().map(|p| [p[0], p[1]]).collect();
    let tiles = laz_tiles(&dir)?;
    let trees = trees::place(&tiles, &line, half, road_half, a.shrub_reach.unwrap_or(40.), None, &|m| say!("{m}"))?;
    say!("{}", summary(&trees, &line, half));
    let json: Vec<serde_json::Value> = trees
        .iter()
        .map(|t| {
            let mut tree = serde_json::json!({ "e": round(t.e, 2), "n": round(t.n, 2), "ground_z": round(t.ground_z, 2),
                "height": round(t.height, 1), "crown_radius": round(t.crown_radius, 1), "kind": t.kind.name() });
            if t.fill {
                tree["fill"] = true.into();
            }
            tree
        })
        .collect();
    let doc = serde_json::json!({ "crs": "EPSG:3812", "trees": json });
    std::fs::write(&out, serde_json::to_string(&doc).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", out.display()))
}

fn poles_command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let a = parse(args)?;
    let route = a.route.ok_or("--route required")?;
    let (from_km, to_km) = (a.from.ok_or("--from required")?, a.to.ok_or("--to required")?);
    let (dir, out) = (a.lidar.ok_or("--lidar required")?, a.out.ok_or("--out required")?);
    let (_, full) = read_route(&route, from_km, to_km, 4.5, a.smooth.unwrap_or(2.))?;
    let line: Vec<[f64; 2]> =
        cut_with_margin(&full, from_km, to_km, a.margin).points.iter().map(|p| [p[0], p[1]]).collect();
    // --picc DIR: the survey's poles stand where the columns found none (`poles::detect`).
    let mut anchors: Vec<[f64; 2]> = match &a.picc {
        Some(dir) => crate::picc::read(dir)?.poles,
        None => Vec::new(),
    };
    // --osm-power (with --cache DIR): the mapped power lines and poles, kept under the cache's osm dir. A pole near
    // a `power=line|minor_line` way runs medium voltage (three wires); the other poles run low voltage (one cable).
    let (ways, nodes) = match a.osm_power {
        true => {
            let cache = a.cache.clone().ok_or("--osm-power needs --cache DIR")?;
            let (ways, nodes) = osm::fetch_power(&cache, &line, a.half_width.unwrap_or(300.))?;
            say!("osm power: {} lines, {} poles", ways.len(), nodes.len());
            (ways.into_iter().map(|w| w.line).collect::<Vec<_>>(), nodes)
        }
        false => (Vec::new(), Vec::new()),
    };
    let near_way = |e: f64, n: f64| ways.iter().any(|w| poles::dist_to_way(e, n, w) <= poles::MV_WAY_REACH);
    // The survey's poles take the medium-voltage bare height near a way, the low-voltage one elsewhere.
    let bare_lv = match (a.picc_bare, a.osm_power) {
        (Some(m), _) => Some(m),
        (None, true) => Some(poles::LV_BARE),
        (None, false) => None,
    };
    let mut bare_at: Vec<f64> = Vec::new();
    if a.osm_power {
        bare_at = anchors
            .iter()
            .map(|p| if near_way(p[0], p[1]) { poles::MV_BARE } else { bare_lv.unwrap_or(poles::LV_BARE) })
            .collect();
        // The mapped pole nodes on the ways with no surveyed pole near them join the anchors at the taller height.
        let mut added = 0;
        for node in nodes.iter().filter(|p| !p.tower) {
            if ways.iter().any(|w| poles::dist_to_way(node.e, node.n, w) <= poles::ON_WAY_REACH)
                && anchors.iter().all(|p| (p[0] - node.e).hypot(p[1] - node.n) > poles::OSM_NEAR)
            {
                anchors.push([node.e, node.n]);
                bare_at.push(poles::MV_BARE);
                added += 1;
            }
        }
        say!("osm power: {added} mapped poles with no surveyed pole within {} m", poles::OSM_NEAR);
    }
    let mut set = poles::place(
        &laz_tiles(&dir)?,
        &line,
        a.half_width.unwrap_or(300.),
        poles::Survey { at: &anchors, bare: bare_lv, bare_at: a.osm_power.then_some(&bare_at).map(|b| b.as_slice()) },
        None,
        &|m| say!("{m}"),
    )?;
    set.credit = (!anchors.is_empty()).then(|| crate::picc::CREDIT.to_string());
    if a.osm_power && !anchors.is_empty() {
        // A surveyed pole the returns found after all (possibly in the next block) keeps the column's height,
        // not the bare one: drop the anchor pole where a column stands within `ANCHOR_NEAR` of it.
        let at_anchor = |p: &poles::Pole| anchors.iter().any(|a| p.e == a[0] && p.n == a[1]);
        let mut drop = vec![false; set.poles.len()];
        for (i, p) in set.poles.iter().enumerate() {
            if at_anchor(p)
                && set
                    .poles
                    .iter()
                    .enumerate()
                    .any(|(j, q)| j != i && !at_anchor(q) && (q.e - p.e).hypot(q.n - p.n) <= poles::ANCHOR_NEAR)
            {
                drop[i] = true;
            }
        }
        let before = set.poles.len();
        let mut kept = Vec::new();
        for (i, p) in set.poles.iter().enumerate() {
            if !drop[i] {
                kept.push(*p);
            }
        }
        set.poles = kept;
        let dropped = before - set.poles.len();
        if dropped > 0 {
            say!("osm power: {dropped} surveyed poles stand on a returns column; kept the column");
        }
    }
    if a.osm_power {
        // Every pole is concrete; the ones near a way run three wires, the others one cable.
        let mv: Vec<bool> = set.poles.iter().map(|p| near_way(p.e, p.n)).collect();
        for (p, mv) in set.poles.iter_mut().zip(&mv) {
            (p.concrete, p.bundle) = (Some(true), Some(!mv));
        }
        let mv_spans = poles::spans_along(&set.poles, &ways, &mv);
        // The low-voltage poles link along the road, same side first.
        let lv: Vec<usize> = mv.iter().enumerate().filter(|(_, mv)| !**mv).map(|(i, _)| i).collect();
        let sub: Vec<poles::Pole> = lv.iter().map(|&i| set.poles[i]).collect();
        let side: Vec<f64> = sub.iter().map(|p| poles::side_of(&line, p.e, p.n)).collect();
        let lv_spans: Vec<[usize; 2]> =
            poles::link_sided(&sub, &side).into_iter().map(|[i, j]| [lv[i], lv[j]]).collect();
        say!(
            "{} poles ({} medium-voltage, {} low-voltage) in {} spans ({} along the mapped ways), {} pylons, {} high-voltage wires",
            set.poles.len(),
            mv.iter().filter(|m| **m).count(),
            lv.len(),
            mv_spans.len() + lv_spans.len(),
            mv_spans.len(),
            set.pylons.len(),
            set.wires.len()
        );
        set.spans = Some(mv_spans.into_iter().chain(lv_spans).collect());
    }
    let spans = set.spans.clone().unwrap_or_else(|| poles::link(&set.poles));
    say!(
        "{} poles in {} spans, {} pylons, {} high-voltage wires",
        set.poles.len(),
        spans.len(),
        set.pylons.len(),
        set.wires.len()
    );
    let json = serde_json::to_string(&poles::to_json(&set)).map_err(|e| e.to_string())?;
    std::fs::write(&out, json).map_err(|e| format!("{}: {e}", out.display()))
}

/// `picc`: the PICC layers in `--picc DIR` as one bake JSON, and with `--route` the fences beside the line as `--fences` runs.
fn picc_command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let a = parse(args)?;
    let (dir, out) = (a.picc.ok_or("--picc required")?, a.out.ok_or("--out required")?);
    let data = crate::picc::read(&dir)?;
    say!(
        "{} poles, {} pylons, {} trees, {} hedges, {} fences, {} walls, {} bank tops, {} bank feet",
        data.poles.len(),
        data.pylons.len(),
        data.trees.len(),
        data.hedges.len(),
        data.fences.len(),
        data.walls.len(),
        data.bank_tops.len(),
        data.bank_feet.len()
    );
    let mut json = crate::picc::to_json(&data);
    if let Some(route) = a.route {
        let to_km = a.to.ok_or("--to required with --route")?;
        let (_, full) = read_route(&route, a.from.unwrap_or(0.), to_km, 4.5, a.smooth.unwrap_or(2.))?;
        let line: Vec<[f64; 2]> = full.points.iter().map(|p| [p[0], p[1]]).collect();
        let runs = crate::picc::fence_runs(&data.fences, &line, 3., 15.);
        say!("{} fence runs, {:.0} m", runs.len(), runs.iter().map(|r| r.1 - r.0).sum::<f64>());
        json["fence_runs"] = runs
            .iter()
            .map(|r| serde_json::json!({ "from": r.0, "to": r.1, "side": if r.2 > 0 { "left" } else { "right" }, "posts": "wood" }))
            .collect();
    }
    std::fs::write(&out, serde_json::to_string(&json).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", out.display()))
}

/// `osm-check`: the fitted line against OSM's highways and the LiDAR's paved strip every 5 m, as CSV and a summary.
fn osm_check_command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let a = parse(args)?;
    let route = a.route.ok_or("--route required")?;
    let (from_km, to_km) = (a.from.ok_or("--from required")?, a.to.ok_or("--to required")?);
    let (cache, dir, out) = (a.cache.ok_or("--cache required")?, a.lidar, a.out.ok_or("--out DIR required")?);
    let (wgs, full) = read_route(&route, from_km, to_km, 4.5, a.smooth.unwrap_or(2.))?;
    let _ = wgs;
    let (lo, hi) = ((from_km * 1000. - 60.).max(0.), (to_km * 1000. + 50.).min(full.length()));
    let raw = cut(&full, lo, hi);
    let (lon, lat) = bounds(&raw, 120.);
    let terrain = a.terrain.unwrap_or_else(|| TERRAIN.into());
    let dem = assemble(&terrain, a.zoom.unwrap_or(17), lon, lat, &cache.join("dem"))?;
    let ground = |x: f64, y: f64| dem.height(x, y);
    let (fitted, _) = profile::fit(&raw, &ground, 4.5);
    let plan: Vec<[f64; 2]> = fitted.points.iter().map(|p| [p[0], p[1]]).collect();
    let ways = osm::fetch_highways(&cache, &plan)?;
    let strips = match &dir {
        Some(dir) => paved::along(&paved::Cloud::load(&laz_tiles(dir)?, &fitted, 12.)?, &fitted),
        None => Vec::new(),
    };
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    osmroads::report(&raw, &fitted, &ways, &strips, lo, &out)
}

/// `road-fit`: the current paved strip against a LiDAR/photo/OSM fit, or PICC-primary fit with `--road-source picc`;
/// each station is written to DIR/road-fit.csv with current, fitted and extents edges and its route position.
fn road_fit_command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let a = parse(args)?;
    let route = a.route.ok_or("--route required")?;
    let (from_km, to_km) = (a.from.ok_or("--from required")?, a.to.ok_or("--to required")?);
    let (cache, dir, out) =
        (a.cache.ok_or("--cache required")?, a.lidar.ok_or("--lidar required")?, a.out.ok_or("--out DIR required")?);
    let (_, full) = read_route(&route, from_km, to_km, 4.5, a.smooth.unwrap_or(2.))?;
    let (lo, hi) = ((from_km * 1000. - 60.).max(0.), (to_km * 1000. + 50.).min(full.length()));
    let raw = cut(&full, lo, hi);
    let (lon, lat) = bounds(&raw, 120.);
    let terrain = a.terrain.unwrap_or_else(|| TERRAIN.into());
    let dem = assemble(&terrain, a.zoom.unwrap_or(17), lon, lat, &cache.join("dem"))?;
    let ground = |x: f64, y: f64| dem.height(x, y);
    let (line, _) = profile::fit(&raw, &ground, 4.5);
    let guide = osmroads::Guide::new(&cache, &line)?;
    let t = std::time::Instant::now();
    let (cloud, canopy) = crate::roadfit::load(&laz_tiles(&dir)?, &line, 12.)?;
    say!("road-fit: LiDAR in {:.1} s", t.elapsed().as_secs_f64());
    let current_strips = paved::along(&cloud, &line);
    let current = match a.osm_roads.as_deref() {
        Some("guide" | "paved") => osmroads::assist(&current_strips, &guide.samples, &guide.ways, &guide.stubs).0,
        None | Some("sideroads" | "off") => current_strips,
        Some(other) => return Err(format!("--osm-roads: guide, paved, sideroads or off, not {other}")),
    };
    let road_source = a.road_source.as_deref().unwrap_or("lidar");
    if !matches!(road_source, "lidar" | "picc") {
        return Err(format!("--road-source: lidar or picc, not {road_source}"));
    }
    let photo = crate::roadfit::Ortho::new(&cache);
    let survey_lines = a.picc.as_deref().map(crate::picc::road_edges).transpose()?;
    if road_source == "picc" && survey_lines.is_none() {
        return Err("--road-source picc needs --picc DIR".into());
    }
    let survey = survey_lines.as_deref().map(crate::roadfit::RoadEdges::new);
    let t = std::time::Instant::now();
    let (mut joint, used) = match (road_source, survey.as_ref()) {
        ("picc", Some(survey)) => crate::roadfit::strips_picc_primary(
            &line,
            &cloud,
            Some(&canopy),
            Some(&photo),
            Some(&guide.samples),
            survey,
            &[],
        ),
        ("picc", None) => return Err("--road-source picc needs --picc DIR".into()),
        _ => crate::roadfit::strips_with_edges(
            &line,
            &cloud,
            Some(&canopy),
            Some(&photo),
            Some(&guide.samples),
            survey.as_ref(),
        ),
    };
    if road_source == "picc" && matches!(a.osm_roads.as_deref(), Some("guide" | "sideroads")) {
        (joint, _) = osmroads::clamp_mouths(&joint, &guide.ways, &guide.stubs);
    }
    say!(
        "road-fit: {} stations in {:.1} s; LiDAR counted at {}, photo {}, OSM {}, PICC edges at {} (paired {})",
        used.stations,
        t.elapsed().as_secs_f64(),
        used.lidar,
        used.photo,
        used.osm,
        used.picc,
        used.picc_pairs
    );
    let ec = paved::extents(&current);
    let ej = if road_source == "picc" { paved::extents_fitted(&joint) } else { paved::extents(&joint) };
    let ef = paved::extents_fitted(&joint);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let cell = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.3}"));
    let mut text = String::from(
        "s,route,x,y,tx,ty,osm,cur_lo,cur_hi,new_lo,new_hi,ext_cur_lo,ext_cur_hi,ext_new_lo,ext_new_hi,fit_new_lo,fit_new_hi\n",
    );
    let mut misses: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    for (k, (c, j)) in current.iter().zip(&joint).enumerate() {
        let (p, tangent) = line.sample(c.s);
        let osm = guide.samples.get(k).and_then(|q| q.offset);
        let (cl, ch) = c.edges.unzip();
        let (jl, jh) = j.edges.unzip();
        if let Some(o) = osm {
            misses[0].push(((ec[0][k] + ec[1][k]) / 2. - o).abs());
            misses[1].push(((ef[0][k] + ef[1][k]) / 2. - o).abs());
        }
        text.push_str(&format!(
            "{:.0},{:.0},{:.2},{:.2},{:.4},{:.4},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}\n",
            c.s,
            lo + fitted_to_route(&raw, &line, c.s),
            p[0],
            p[1],
            tangent[0],
            tangent[1],
            cell(osm),
            cell(cl),
            cell(ch),
            cell(jl),
            cell(jh),
            ec[0][k],
            ec[1][k],
            ej[0][k],
            ej[1][k],
            ef[0][k],
            ef[1][k]
        ));
    }
    std::fs::write(out.join("road-fit.csv"), text).map_err(|e| format!("{}: {e}", out.display()))?;
    for (name, (m, e)) in [("current", (&misses[0], &ec)), ("joint-fitted", (&misses[1], &ef))] {
        let widths: Vec<f64> = e[0].iter().zip(&e[1]).map(|(l, h)| h - l).collect();
        let middles: Vec<f64> = e[0].iter().zip(&e[1]).map(|(l, h)| ((l + h) / 2.).abs()).collect();
        say!(
            "road-fit {name}: middle off OSM p50 {:.2} p90 {:.2} max {:.2} m; width p10 {:.1} p50 {:.1} p90 {:.1} m; middle off the line p50 {:.2} p90 {:.2} m",
            osmroads::quantile(m, 0.5),
            osmroads::quantile(m, 0.9),
            osmroads::quantile(m, 1.),
            osmroads::quantile(&widths, 0.1),
            osmroads::quantile(&widths, 0.5),
            osmroads::quantile(&widths, 0.9),
            osmroads::quantile(&middles, 0.5),
            osmroads::quantile(&middles, 0.9)
        );
    }
    Ok(())
}

fn round(v: f64, decimals: i32) -> f64 {
    let k = 10f64.powi(decimals);
    (v * k).round() / k
}

/// Count per kind, height percentiles and stems per hectare over the corridor (its length times its width).
fn summary(trees: &[trees::TreePlacement], line: &[[f64; 2]], half: f64) -> String {
    let length: f64 = line.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    let hectares = length * 2. * half / 10_000.;
    let count = |k| trees.iter().filter(|t| t.kind == k).count();
    let shrubs = count(trees::Kind::Shrub);
    let trees: Vec<_> = trees.iter().filter(|t| t.kind != trees::Kind::Shrub).collect();
    let mut heights: Vec<f64> = trees.iter().map(|t| t.height).collect();
    heights.sort_by(f64::total_cmp);
    let pct = |p: f64| heights.get(((heights.len() as f64 - 1.) * p).round() as usize).copied().unwrap_or(0.);
    let count = |k| trees.iter().filter(|t| t.kind == k).count();
    format!(
        "{} trees ({} conifer, {} broadleaf) and {} shrubs, {:.0} per ha over {:.1} ha; height p10 {:.1} p50 {:.1} p90 {:.1} max {:.1} m",
        trees.len(),
        count(trees::Kind::Conifer),
        count(trees::Kind::Broadleaf),
        shrubs,
        trees.len() as f64 / hectares.max(1e-9),
        hectares,
        pct(0.1),
        pct(0.5),
        pct(0.9),
        pct(1.)
    )
}

#[cfg(feature = "fetch")]
fn assemble(url: &str, zoom: u8, lon: (f64, f64), lat: (f64, f64), cache: &Path) -> Result<Dem, String> {
    use crate::pmtiles::{Archive, HttpSource};
    let archives = std::cell::RefCell::new(std::collections::HashMap::new());
    let fetch = |z: u8, x: u32, y: u32| {
        let url = if url == TERRAIN && z >= 6 {
            format!("{TERRAIN_DIR}6-{}-{}.pmtiles", x >> (z - 6), y >> (z - 6))
        } else {
            url.to_owned()
        };
        let mut archives = archives.borrow_mut();
        if !archives.contains_key(&url) {
            let opened = Archive::open(HttpSource::new(url.clone()))?;
            archives.insert(url.clone(), opened);
        }
        archives[&url].tile(z, x, y)
    };
    Dem::assemble(zoom, lon.0, lat.0, lon.1, lat.1, cache, Some(&fetch))
}

#[cfg(not(feature = "fetch"))]
fn assemble(_url: &str, zoom: u8, lon: (f64, f64), lat: (f64, f64), cache: &Path) -> Result<Dem, String> {
    Dem::assemble(zoom, lon.0, lat.0, lon.1, lat.1, cache, None)
}

/// Which ends of the cut are the stage's (`--rally-ends`): a piece of a stage has the stage's start or finish only where
/// its own end is the stage's.
fn rally_ends(given: Option<&str>) -> Result<[bool; 2], String> {
    match given {
        None | Some("both") => Ok([true, true]),
        Some("start") => Ok([true, false]),
        Some("finish") => Ok([false, true]),
        Some("none") => Ok([false, false]),
        Some(other) => Err(format!("--rally-ends: both, start, finish or none, not {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_console_copy_of_a_feature_collection_reads_its_line() {
        let text = r#"'{"type":"FeatureCollection","features":[{"type":"Feature","properties":{},"geometry":{"type":"Point","coordinates":[1,2]}},{"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[[5.7,50.3],[5.8,50.4]]}}]}'"#;
        assert_eq!(route_points(text).unwrap(), vec![[5.7, 50.3], [5.8, 50.4]]);
        assert!(route_points(r#"{"type":"Point","coordinates":[1,2]}"#).is_err());
    }

    #[test]
    fn a_cut_keeps_the_stretch_with_interpolated_ends() {
        let line = Line::new((0..=10).map(|i| [f64::from(i) * 10., 0., 0.]).collect(), vec![4.; 11]);
        let part = cut(&line, 15., 42.);
        assert_eq!(part.points.first().unwrap()[0], 15.);
        assert_eq!(part.points.last().unwrap()[0], 42.);
        assert!((part.length() - 27.).abs() < 1e-9);
        assert_eq!(part.points.len(), 5);
    }

    #[test]
    fn hand_list_distances_are_route_metres_on_the_fitted_line() {
        let straight = Line::new((0..=10).map(|i| [f64::from(i) * 10., 0., 0.]).collect(), vec![5.; 11]);
        assert_eq!(route_to_arc(&straight, &straight, 42.), 42.);
        assert_eq!(route_to_arc(&straight, &straight, 500.), 100.);
        // A bend the fit cuts: the route runs over it, the fitted line under it.
        let route = Line::new(vec![[0., 0., 0.], [50., 20., 0.], [100., 0., 0.]], vec![5.; 3]);
        let fitted = Line::new(vec![[0., 0., 0.], [100., 0., 0.]], vec![5.; 2]);
        assert!((route_to_arc(&route, &fitted, 0.)).abs() < 1e-9);
        assert!((route_to_arc(&route, &fitted, route.length()) - 100.).abs() < 1e-9);
        // The bend's middle (route ~54) sits over fitted ~50: the conversion shortens.
        assert!((route_to_arc(&route, &fitted, route.length() / 2.) - 50.).abs() < 2.);
    }

    /// Every hand list's `from`/`to` through [`hand_lists_to_arc`]: kept and shortened over the bend, dropped outside.
    #[test]
    fn every_hand_list_converts_from_route_metres_to_the_fitted_arc() {
        // A bend the fit cuts: the route runs over it (about 108 m), the fitted line under it (100 m).
        let route = Line::new(vec![[0., 0., 0.], [50., 20., 0.], [100., 0., 0.]], vec![5.; 3]);
        let fitted = Line::new(vec![[0., 0., 0.], [100., 0., 0.]], vec![5.; 2]);
        let to_arc = |s: f64| route_to_arc(&route, &fitted, s);
        let (lo, hi) = (0., route.length());
        let mut rails = barriers::rails_from_json(
            r#"{"guardrails":[{"from":10,"to":40,"side":"right"},{"from":200,"to":300,"side":"left"}]}"#,
        )
        .unwrap();
        let mut fences = barriers::fences_from_json(
            r#"{"fences":[{"from":10,"to":40,"side":"left"},{"from":200,"to":300,"side":"right"}]}"#,
        )
        .unwrap();
        let mut runs = crate::gutters::parse(
            r#"{"gutters":[{"from":10,"to":40,"side":"left"},{"from":200,"to":300,"side":"right"}]}"#,
        )
        .unwrap();
        let mut look = crate::look::Look::parse(
            r#"{"sections":[{"from":10,"to":40,"gain":0.5}],"markings":[{"kind":"edge","from":10,"to":40}],"damp":[{"from":10,"to":40,"strength":0.5}],
                "verges":[{"from":10,"to":40,"kind":"mown"},{"from":200,"to":300,"kind":"rank"}]}"#,
        )
        .unwrap();
        hand_lists_to_arc(&to_arc, lo, hi, &mut rails, &mut fences, Some(&mut runs), Some(&mut look));
        // The far ranges do not reach this cut: dropped.
        assert_eq!(rails.len(), 1);
        assert_eq!(fences.len(), 1);
        assert_eq!(runs.len(), 1);
        assert_eq!((look.sections.len(), look.markings.len(), look.damp.len()), (1, 1, 1));
        assert_eq!(
            (look.verges.len(), look.verges[0].from, look.verges[0].to),
            (1, look.markings[0].from, look.markings[0].to)
        );
        // Onto the fitted line: shorter than the route metres, in order, at the bend's shortening.
        for (from, to) in [
            (rails[0].from, rails[0].to),
            (fences[0].from, fences[0].to),
            (runs[0].from, runs[0].to),
            (look.sections[0].from, look.sections[0].to),
            (look.markings[0].from, look.markings[0].to),
            (look.damp[0].from, look.damp[0].to),
        ] {
            assert!(from < to, "{from}..{to}");
            assert!((from - to_arc(10.)).abs() < 1e-9 && (to - to_arc(40.)).abs() < 1e-9);
            assert!(to - from < 30., "{from}..{to}");
        }
        // A piece of a route that comes back beside itself: a range from before the piece begins at the piece's start,
        // not where the piece's line passes the range's far beginning.
        let route = Line::new(vec![[0., 0., 0.], [100., 0., 0.], [100., 20., 0.], [0., 20., 0.]], vec![5.; 4]);
        let piece = Line::new(vec![[100., 20., 0.], [0., 20., 0.]], vec![5.; 2]);
        let to_arc = |s: f64| route_to_arc(&route, &piece, s);
        let mut look = crate::look::Look::parse(r#"{"markings":[{"kind":"edge","from":10,"to":150}]}"#).unwrap();
        hand_lists_to_arc(&to_arc, 120., 220., &mut Vec::new(), &mut Vec::new(), None, Some(&mut look));
        let m = &look.markings[0];
        assert!(m.from.abs() < 1e-9 && (m.to - 30.).abs() < 1e-9, "{}..{}", m.from, m.to);
        // A straight cut is the identity.
        let straight = Line::new((0..=10).map(|i| [f64::from(i) * 10., 0., 0.]).collect(), vec![5.; 11]);
        let to_arc = |s: f64| route_to_arc(&straight, &straight, s);
        let mut rails = barriers::rails_from_json(r#"{"guardrails":[{"from":10,"to":40,"side":"right"}]}"#).unwrap();
        let mut fences = barriers::fences_from_json(r#"{"fences":[{"from":10,"to":40,"side":"left"}]}"#).unwrap();
        let mut runs = crate::gutters::parse(r#"{"gutters":[{"from":10,"to":40,"side":"left"}]}"#).unwrap();
        let mut look = crate::look::Look::parse(r#"{"sections":[{"from":10,"to":40,"gain":0.5}]}"#).unwrap();
        hand_lists_to_arc(&to_arc, 0., straight.length(), &mut rails, &mut fences, Some(&mut runs), Some(&mut look));
        assert_eq!((rails[0].from, rails[0].to), (10., 40.));
        assert_eq!((fences[0].from, fences[0].to), (10., 40.));
        assert_eq!((runs[0].from, runs[0].to), (10., 40.));
        assert_eq!((look.sections[0].from, look.sections[0].to), (10., 40.));
    }
}
