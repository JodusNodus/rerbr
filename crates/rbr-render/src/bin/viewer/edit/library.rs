//! The props library in the editor: the index (`--props-index`), the palette's filter and search, and the box a model
//! stands for in the overlay. Pure apart from the file read.

use super::geo::along;
use glam::Vec2;
use rbr_stage_edits::{Index, Model, TreeKind};
use std::path::{Path, PathBuf};

/// The box drawn for an id the index does not list, metres (width, depth, height).
pub const MISSING: [f64; 3] = [1.0, 1.0, 1.0];

/// One tree-set entry: the role it lists under and the species name it suggests (its folder, prettified).
#[derive(Clone, Debug)]
pub struct TreeEntry {
    pub role: String,
    pub name: String,
    pub kind: TreeKind,
}

/// The stage's tree set (`--tree-set FILE`): its entries by role, or why there are none.
#[derive(Clone, Debug, Default)]
pub struct TreeManifest {
    pub entries: Vec<TreeEntry>,
    pub error: Option<String>,
}

/// The thumbnail of a props-library model, cached beside its index (`previews/<id>.png`, `/` as `__`).
pub fn thumb_path(index_path: &Path, id: &str) -> PathBuf {
    index_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("previews")
        .join(format!("{}.png", id.replace('/', "__")))
}

/// The index, or why there is none, with the palette's filter and search.
#[derive(Debug, Default)]
pub struct Library {
    pub path: Option<PathBuf>,
    pub index: Index,
    pub error: Option<String>,
    /// The stage's tree set, for the Tree tool's species.
    pub trees: TreeManifest,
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

    /// The tree set of `--tree-set FILE`; a failure is kept to be shown, not returned.
    pub fn load_trees(&mut self, path: Option<&Path>) {
        if let Some(path) = path {
            match TreeManifest::load(path) {
                Ok(trees) => self.trees = trees,
                Err(e) => self.trees.error = Some(e),
            }
        }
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

impl TreeManifest {
    /// The roles that plant as each tree kind.
    fn kind_of(role: &str) -> Option<TreeKind> {
        match role {
            "conifer" | "larch" => Some(TreeKind::Conifer),
            "broadleaf" | "bare" | "half" | "poplar" => Some(TreeKind::Broadleaf),
            "shrub" | "bracken" | "hedge" | "neat" | "fern" | "bramble" | "scrub" => Some(TreeKind::Shrub),
            _ => None,
        }
    }

    /// The entries of the tree-set manifest file: each role's `path` folders, prettified, with the kind the
    /// role plants as. Unknown roles are skipped (the build's own roles stay the authority).
    pub fn load(path: &Path) -> Result<TreeManifest, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("tree set {}: {e}", path.display()))?;
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("tree set {}: {e}", path.display()))?;
        let mut entries = Vec::new();
        let roles = json.as_object().ok_or_else(|| format!("tree set {}: not an object", path.display()))?;
        for (role, list) in roles {
            let Some(kind) = Self::kind_of(role) else { continue };
            let Some(list) = list.as_array() else { continue };
            for entry in list {
                let Some(folder) = entry.get("path").and_then(|p| p.as_str()) else { continue };
                let name = folder.rsplit('/').next().unwrap_or(folder);
                let name = name.replace('_', " ");
                let name = name.strip_suffix(" tree").unwrap_or(&name).to_owned();
                entries.push(TreeEntry { role: role.clone(), name, kind });
            }
        }
        // Manifest order is lost to the map (its keys sort): kinds plant in conifer, broadleaf, shrub order.
        let rank = |kind: &TreeKind| match kind {
            TreeKind::Conifer => 0,
            TreeKind::Broadleaf => 1,
            TreeKind::Shrub => 2,
        };
        entries.sort_by(|a, b| (rank(&a.kind), &a.role, &a.name).cmp(&(rank(&b.kind), &b.role, &b.name)));
        Ok(TreeManifest { entries, error: None })
    }

    /// The entries planting as `kind`, in manifest order.
    pub fn of_kind(&self, kind: TreeKind) -> Vec<&TreeEntry> {
        self.entries.iter().filter(|e| e.kind == kind).collect()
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

    const TREES: &str = r#"{"asset_dir": "x", "conifer": [{"path": "spruce_tree"}],
        "broadleaf": [{"path": "petiolate_oak_tree"}, {"path": "red_oak"}],
        "poplar": [], "shrub": [{"path": "../polyhaven/shrub_02", "node": "shrub_02_a"}],
        "neat": [{"path": "green_ivy_bushy_910"}], "future": [{"path": "odd"}]}"#;

    #[test]
    fn the_tree_set_lists_entries_by_role_with_the_planting_kind() {
        let dir = std::env::temp_dir().join(format!("rbr-edit-trees-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tree-set.json");
        std::fs::write(&file, TREES).unwrap();
        let trees = TreeManifest::load(&file).unwrap();
        assert!(trees.error.is_none());
        // Folders prettified, unknown roles skipped, kinds from the role.
        let names: Vec<(&str, &str)> = trees.entries.iter().map(|e| (e.role.as_str(), e.name.as_str())).collect();
        assert_eq!(
            names,
            [
                ("conifer", "spruce"),
                ("broadleaf", "petiolate oak"),
                ("broadleaf", "red oak"),
                ("neat", "green ivy bushy 910"),
                ("shrub", "shrub 02")
            ]
        );
        assert_eq!(trees.of_kind(TreeKind::Conifer).len(), 1);
        assert_eq!(trees.of_kind(TreeKind::Broadleaf).len(), 2);
        assert_eq!(trees.of_kind(TreeKind::Shrub).len(), 2);
        // A missing file is kept as an error, not a failure.
        let mut library = library();
        library.load_trees(Some(&dir.join("nothing.json")));
        assert!(library.trees.error.unwrap().contains("tree set"));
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
