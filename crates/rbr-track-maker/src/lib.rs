//! Real-world stages as BTB stages (`notes/track-maker.md`): a stage project's sources (a route, open terrain and
//! imagery, OSM) baked into a BTB stage with the writer `rbr_btb_writer` shares. Sources are never copied into the
//! repository.
//!
//! - `geo`: WGS84 and the stage's frame, Belgian Lambert 2008 (EPSG:3812);
//! - `pmtiles`: PMTiles v3 archives read by byte range (Mapterhorn's terrain);
//! - `dem`: Terrarium terrain tiles decoded and sampled;
//! - `build`: one stretch of road and its ground to a BTB stage folder;
//! - `cli`: the `rbr-track-maker` executable.
pub mod build;
pub mod cli;
pub mod dem;
pub mod geo;
pub mod pmtiles;
