//! The props library behind the models drawn in `shot`: the index (`--props-index`) and the box a model stands for.

use rbr_stage_edits::Index;
use std::path::{Path, PathBuf};

/// The box taken for an id the index does not list, metres (width, depth, height).
const MISSING: [f64; 3] = [1.0, 1.0, 1.0];

/// The index and where it was read.
#[derive(Debug, Default)]
pub struct Library {
    pub path: Option<PathBuf>,
    pub index: Index,
}

impl Library {
    /// The library of `--props-index FILE`; a failure is reported and leaves the library empty.
    pub fn load(path: Option<&Path>) -> Library {
        let mut library = Library::default();
        if let Some(path) = path {
            library.path = Some(path.to_owned());
            match Index::load(path) {
                Ok(index) => library.index = index,
                Err(e) => eprintln!("viewer: --props-index: {e}"),
            }
        }
        library
    }

    /// The box (width, depth, height; metres) of the model `id` at `scale`: the index's size, or [`MISSING`].
    pub fn size_of(&self, id: &str, scale: f64) -> [f64; 3] {
        self.index.get(id).map_or(MISSING, |m| m.size.map(|s| s * scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{"version": 1, "models": [
        {"id": "polyhaven/park_bench_01", "name": "Park bench", "category": "furniture", "path": "a.glb",
         "size": [1.8, 0.7, 0.9], "licence": "CC0 1.0", "credit": "Poly Haven"}]}"#;

    #[test]
    fn the_index_loads_and_a_bad_one_leaves_the_library_empty() {
        let dir = std::env::temp_dir().join(format!("rbr-edit-library-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("props-index.json");
        std::fs::write(&good, INDEX).unwrap();
        assert_eq!(Library::load(Some(&good)).index.models.len(), 1);
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{").unwrap();
        assert!(Library::load(Some(&bad)).index.models.is_empty());
        assert!(Library::load(Some(&dir.join("nothing.json"))).index.models.is_empty());
        assert!(Library::load(None).path.is_none());
    }

    #[test]
    fn a_size_scales_and_an_unlisted_id_is_a_one_metre_box() {
        let library = Library { index: Index::from_json(INDEX).unwrap(), ..Library::default() };
        assert_eq!(library.size_of("polyhaven/park_bench_01", 2.0), [3.6, 1.4, 1.8]);
        assert_eq!(library.size_of("nobody/nothing", 2.0), MISSING);
    }
}
