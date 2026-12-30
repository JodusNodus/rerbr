//! Assetto Corsa Rally stages as BTB stages for ReRBR. Readers of the player's own install and the stage mods in it
//! (Unreal's IoStore containers and cooked packages), and the import of one stage into a BTB stage with the BTB writing
//! `rbr_btb_writer` shares. Game files are read in place and never copied into the repository; `notes/acr.md` has the
//! verified findings.
//!
//! - `container`, `content`: the containers, and the files of all of them by path, the mods' over the game's;
//! - `package`, `schema`, `props`, `table`: a package, its objects and their properties (`schema.txt`: the names of the
//!   game's properties, written by `scripts/gen-acr-schema.py`);
//! - `level`: a stage's level with what it streams, and the components it draws;
//! - `mesh`, `texture`, `material`, `look`, `layer`, `ground`, `mixture`, `scenery`: the drawn world;
//! - `course`, `pacenotes`: the driveline, the gates and the calls;
//! - `collision`, `solid`, `surface`: the driven surface and its RBR ids;
//! - `kit`: a stage in the form its author's tools build it from, instead of a level;
//! - `frame`: the game's axes to the stage's;
//! - `listing`, `import`, `cli`, `dev`: the conversion and its interfaces.
#[cfg(test)]
#[global_allocator]
static ALLOCATOR: rbr_formats::damage::Capped = rbr_formats::damage::Capped;

pub mod cli;
pub mod collision;
pub mod container;
pub mod content;
pub mod course;
pub mod dev;
pub mod frame;
pub mod ground;
pub mod import;
pub mod kit;
pub mod layer;
pub mod level;
pub mod listing;
pub mod look;
pub mod material;
pub mod mesh;
pub mod mixture;
pub mod pacenotes;
pub mod package;
pub mod props;
pub mod scenery;
pub mod schema;
pub mod solid;
pub mod surface;
pub mod table;
#[cfg(test)]
mod testing;
pub mod texture;

/// `work` done for every item on every core; the results in the items' order.
pub(crate) fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(items.len().max(1));
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut own = Vec::new();
                    while let Some((at, item)) = {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        items.get(at).map(|item| (at, item))
                    } {
                        own.push((at, work(item)));
                    }
                    own
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_else(|p| std::panic::resume_unwind(p))).collect()
    });
    done.sort_unstable_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, r)| r).collect()
}
