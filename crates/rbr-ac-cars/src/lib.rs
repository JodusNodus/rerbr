//! Assetto Corsa cars as NGP physics packs (experimental, proof of concept). `source` reads a car's `data` (an
//! unpacked folder, or the `data.acd` in memory, never written anywhere), `text` the files' syntax, `car` the typed
//! values the conversion uses. Source files are read in place from the player's install and never copied.
pub mod acd;
pub mod add;
pub mod car;
pub mod convert;
pub mod corpus;
pub mod gears;
pub mod geometry;
pub mod linkage;
pub mod lsp_patch;
pub mod material;
pub mod model;
pub mod ngp_adapter;
pub mod protection;
pub mod provenance;
pub mod source;
pub mod spec;
pub mod synth;
pub mod text;
pub mod tree;
