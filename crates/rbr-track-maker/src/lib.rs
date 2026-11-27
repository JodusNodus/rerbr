//! Real-world stages as BTB stages (`notes/track-maker.md`): a stage project's sources (a route, open terrain and
//! imagery, OSM) baked into a BTB stage with the writer `rbr_btb_writer` shares. Sources are never copied into the
//! repository.
//!
//! - `geo`: WGS84 and the stage's frame, Belgian Lambert 2008 (EPSG:3812);
//! - `pmtiles`: PMTiles v3 archives read by byte range (Mapterhorn's terrain);
//! - `dem`: Terrarium terrain tiles decoded and sampled;
//! - `lidar`, `trees`: SPW's point cloud read by tile; the trees (tops, crowns, kinds) found in it;
//! - `gltf`, `treeset`: Poly Haven tree models read and baked to cards, the placements drawn with them;
//! - `ortho`: SPW orthophotos fetched, cached and decoded, the ground's colour;
//! - `road`: the road's asphalt texture, tinted to the imagery, its edges worn;
//! - `route`: a traced route cleaned of repeats and reversals, smoothed;
//! - `profile`: the road found in the terrain, the line moved onto it with its width;
//! - `rock`: the cuttings' rock faces found in the LiDAR's ground returns (painted slate and moss, rock detail);
//! - `ditch`: the verge cut from the LiDAR's ground returns (ditches, the edge drop);
//! - `bridge`: decks over the dips a bare-earth terrain leaves where bridges were;
//! - `osm`, `buildings`: OSM footprints (Overpass, cached) given heights and roofs from the LiDAR, drawn as walls and a roof;
//! - `deck`: a bridge's slab and parapets, drawn open underneath, the parapets colliding;
//! - `build`: one stretch of road and its ground to a BTB stage folder;
//! - `cli`: the `rbr-track-maker` executable.
pub mod bank;
pub mod barriers;
pub mod bridge;
pub mod build;
pub mod buildings;
pub mod cli;
pub mod deck;
pub mod dem;
pub mod detail;
pub mod ditch;
pub mod geo;
pub mod gutters;
pub mod gltf;
pub mod grass;
pub mod leaffall;
pub mod lidar;
pub mod lines;
pub mod litter;
pub mod look;
pub mod ortho;
pub mod osm;
pub mod osmroads;
pub mod paved;
pub mod pavement;
pub mod pmtiles;
pub mod poles;
pub mod profile;
pub mod props;
pub mod road;
pub mod rock;
pub mod route;
pub mod shrubs;
pub mod sideroads;
pub mod treemodel;
pub mod trees;
pub mod treeset;
pub mod understorey;
pub mod verge;
pub mod yards;
