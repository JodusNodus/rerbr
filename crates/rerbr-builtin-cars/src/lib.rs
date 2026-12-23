//! The built-in cars as the launcher carries them (`build.rs` writes both from `data/cars/`). Kept in a crate of its
//! own: in the launcher's, an optimised build copied the archive once per codegen unit and took over 18 GB with two
//! cars. Here it is one unit and the launcher only links to it.

static ARCHIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/builtin-cars.zip"));

/// The archive of every built-in car, `<id>/car.json` and `<id>/Cars/...`.
#[inline(never)]
pub fn archive() -> &'static [u8] {
    ARCHIVE
}

/// One `<id> <version>` line per built-in car.
pub static VERSIONS: &str = include_str!(concat!(env!("OUT_DIR"), "/builtin-cars.txt"));
