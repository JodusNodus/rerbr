//! The props library in the editor: the index (`--props-index`), the palette's filter and search, and the box a model
//! stands for in the overlay. Pure apart from the file read.

use super::geo::along;
use glam::Vec2;
use rbr_stage_edits::{Index, Model};
use std::path::{Path, PathBuf};

/// The box drawn for an id the index does not list, metres (width, depth, height).
pub const MISSING: [f64; 3] = [1.0, 1.0, 1.0];

/// The index, or why there is none, with the palette's filter and search.
#[derive(Debug, Default)]
pub struct Library {
    pub path: Option<PathBuf>,
    pub index: Index,
    pub error: Option<String>,
    /// The category the list is limited to; empty for all.
    pub category: String,
    pub search: String,
    /// The id the Place prop tool places.
    pub chosen: Option<String>,
    pub scale: f64,
}

impl Library {
    /// The library of `--props-index FILE`; a failure is kept to be shown, not returned.
    pub fn load(path: Option<&Path>) -> Library {
        let mut library = Library { scale: 1.0, ..Library::default() };
        if let Some(path) = path {
            library.path = Some(path.to_owned());
            match Index::load(path) {
                Ok(index) => library.index = index,
                Err(e) => library.error = Some(e),
            }
        }
        library
    }

    /// The categories of the index, sorted.
    pub fn categories(&self) -> Vec<&str> {
        let mut all: Vec<&str> = self.index.models.iter().map(|m| m.category.as_str()).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The models in the category filter whose name or id holds every word of the search (any case).
    pub fn matching(&self) -> Vec<&Model> {
        let search = self.search.to_lowercase();
        self.index
            .models
            .iter()
            .filter(|m| self.category.is_empty() || m.category == self.category)
            .filter(|m| {
                let hay = format!("{} {}", m.name, m.id).to_lowercase();
                search.split_whitespace().all(|word| hay.contains(word))
            })
            .collect()
    }

    pub fn chosen_model(&self) -> Option<&Model> {
        self.chosen.as_deref().and_then(|id| self.index.get(id))
    }

    /// The box (width, depth, height; metres) of the model `id` at `scale`: the index's size, or [`MISSING`]; whether
    /// the index lists it.
    pub fn size_of(&self, id: &str, scale: f64) -> ([f64; 3], bool) {
        match self.index.get(id) {
            Some(m) => (m.size.map(|s| s * scale), true),
            None => (MISSING, false),
        }
    }
}

/// The footprint's corners as map offsets (east, north) from the prop's position, which is the box's centre: front
/// left, front right, back right, back left, seen from above with the front facing `yaw` (degrees clockwise from north).
pub fn corners(yaw: f64, width: f64, depth: f64) -> [Vec2; 4] {
    let front = along(yaw);
    let right = along(yaw + 90.0);
    let (w, d) = ((width / 2.0) as f32, (depth / 2.0) as f32);
    [front * d - right * w, front * d + right * w, -front * d + right * w, -front * d - right * w]
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) const INDEX: &str = r#"{"version": 1, "models": [
        {"id": "polyhaven/park_bench_01", "name": "Park bench", "category": "furniture", "path": "a.glb",
         "size": [1.8, 0.7, 0.9], "licence": "CC0 1.0", "credit": "Poly Haven"},
        {"id": "polyhaven/hay_bale", "name": "Hay bale", "category": "farm", "path": "b.glb",
         "size": [1.2, 1.2, 1.3], "licence": "CC0 1.0", "credit": "Poly Haven"},
        {"id": "kenney/traffic_cone", "name": "Traffic cone", "category": "roadworks", "path": "c.glb",
         "size": [0.4, 0.4, 0.7], "licence": "CC0 1.0", "credit": "Kenney"}]}"#;

    pub(crate) fn library() -> Library {
        Library { index: Index::from_json(INDEX).unwrap(), scale: 1.0, ..Library::default() }
    }

    fn ids(library: &Library) -> Vec<&str> {
        library.matching().iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn the_index_loads_and_a_bad_one_is_kept_as_an_error() {
        let dir = std::env::temp_dir().join(format!("rbr-edit-library-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("props-index.json");
        std::fs::write(&good, INDEX).unwrap();
        let loaded = Library::load(Some(&good));
        assert!(loaded.error.is_none() && loaded.index.models.len() == 3 && loaded.scale == 1.0);
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{").unwrap();
        assert!(Library::load(Some(&bad)).error.unwrap().contains("props index"));
        assert!(Library::load(Some(&dir.join("nothing.json"))).error.is_some());
        let none = Library::load(None);
        assert!(none.error.is_none() && none.matching().is_empty());
    }

    #[test]
    fn the_list_filters_by_category_and_searches_names_and_ids() {
        let mut library = library();
        assert_eq!(library.categories(), ["farm", "furniture", "roadworks"]);
        assert_eq!(ids(&library).len(), 3);
        library.category = "farm".into();
        assert_eq!(ids(&library), ["polyhaven/hay_bale"]);
        library.category.clear();
        library.search = "BENCH".into();
        assert_eq!(ids(&library), ["polyhaven/park_bench_01"]);
        library.search = "kenney cone".into();
        assert_eq!(ids(&library), ["kenney/traffic_cone"]);
        library.search = "polyhaven".into();
        assert_eq!(ids(&library).len(), 2);
        library.category = "roadworks".into();
        assert!(ids(&library).is_empty());
    }

    #[test]
    fn the_footprint_turns_with_the_yaw_and_the_front_is_the_first_edge() {
        let close = |a: Vec2, b: Vec2| (a - b).length() < 1e-5;
        // Facing north: 2 m wide, 1 m deep: the front edge is 0.5 m north, spanning west to east.
        let c = corners(0.0, 2.0, 1.0);
        assert!(close(c[0], Vec2::new(-1.0, 0.5)) && close(c[1], Vec2::new(1.0, 0.5)));
        assert!(close(c[2], Vec2::new(1.0, -0.5)) && close(c[3], Vec2::new(-1.0, -0.5)));
        // Facing east (clockwise 90): the front is 0.5 m east, spanning north to south.
        let c = corners(90.0, 2.0, 1.0);
        assert!(close(c[0], Vec2::new(0.5, 1.0)) && close(c[1], Vec2::new(0.5, -1.0)));
        // South: the front is south.
        let c = corners(180.0, 2.0, 1.0);
        assert!(close(c[0], Vec2::new(1.0, -0.5)) && close(c[1], Vec2::new(-1.0, -0.5)));
    }

    #[test]
    fn a_size_scales_and_an_unlisted_id_is_a_one_metre_box() {
        let library = library();
        assert_eq!(library.size_of("polyhaven/park_bench_01", 2.0), ([3.6, 1.4, 1.8], true));
        assert_eq!(library.size_of("nobody/nothing", 2.0), (MISSING, false));
    }
}
