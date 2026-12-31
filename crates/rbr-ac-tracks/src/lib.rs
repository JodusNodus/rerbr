//! Assetto Corsa tracks as BTB stages. The readers of a track's KN5 models, AI line and data files (`assetto`), and the
//! interface a launcher or a command line calls to list a track's layouts and convert one (`import`); the BTB writing
//! they share with other converters is `rbr-btb-writer`. Source game files are read in place and never copied into the
//! repository. `notes/assetto.md` has what spans the readers, the looks we chose and what is open.
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: rbr_formats::damage::Capped = rbr_formats::damage::Capped;

pub mod assetto;
pub mod cli;
#[cfg(feature = "fixture")]
pub mod fixture;
pub mod import;
