//! Borrowed assets (LOCAL ONLY, `stage.json` option `borrowed`, off by default): ground photos, a grass atlas and shrub or
//! hedge models taken from stages we admire (Crequy, Comb I), to try looks before we make our own. They live under
//! `~/rerbr-tracks/assets/borrowed/<source>/...`, never in git; a set file names them, and every build that uses one lists
//! it under `borrowed` in `tm-build.json`, so what is left to replace before publishing is always known.
//!
//! A set is a JSON file (paths relative to its folder):
//! `{"borrowed": true, "ground": "comb/ground", "grass_atlas": "comb/grass/atlas.dds",
//!   "tree_roles": {"shrub": [{"path": "comb/shrubs/shrub_a", ...}]},
//!   "assets": [{"use": "ground|grass_atlas|trees", "path": "comb/ground", "source_stage": ..., "source_file": ...}]}`.
//! - `ground` is a folder of slot folders (`mud_grass`, `leaf_litter`, `rock_schist`, ...), read before the surf packs.
//! - `grass_atlas` is a DXT5 `.dds` or a `.png` atlas in the layout of `meadow::atlas` (8 x 2 cells), drawn in its place.
//! - `tree_roles` replace those roles of the stage's tree-set manifest (entries as there, paths relative to the set).
//!
//! Each `assets` path holds a `SOURCE.json` with `"borrowed": true`; a build without the option never reads any of it.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// A set in use by one build, and whether its tree roles replaced the stage's.
#[derive(Clone, Copy)]
pub struct Use<'a> {
    pub set: &'a Set,
    pub trees: bool,
}

pub struct Set {
    dir: PathBuf,
    ground: Option<PathBuf>,
    json: Value,
    name: String,
}

impl Set {
    pub fn load(file: &Path) -> Result<Set, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let json: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        if json["borrowed"] != true {
            return Err(format!("{}: not a borrowed set (\"borrowed\": true is missing)", file.display()));
        }
        let dir = file.parent().ok_or("borrowed set: no folder")?.to_path_buf();
        let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("set").to_owned();
        let ground = json["ground"].as_str().map(|g| dir.join(g));
        let set = Set { dir, ground, json, name };
        for asset in set.assets() {
            let path = set.dir.join(asset["path"].as_str().ok_or("borrowed set: an asset has no path")?);
            let source = std::fs::read_to_string(path.join("SOURCE.json"))
                .map_err(|e| format!("{}: SOURCE.json: {e}", path.display()))?;
            if serde_json::from_str::<Value>(&source).map_err(|e| e.to_string())?["borrowed"] != true {
                return Err(format!("{}: SOURCE.json does not say borrowed", path.display()));
            }
        }
        Ok(set)
    }

    fn assets(&self) -> &[Value] {
        self.json["assets"].as_array().map_or(&[], Vec::as_slice)
    }

    /// The folder of ground slot folders, read before the surf packs'.
    pub fn ground(&self) -> Option<&Path> {
        self.ground.as_deref()
    }

    /// The grass atlas (a DXT5 `.dds` of 8 x 2 cells), if the set has one.
    pub fn grass_atlas(&self) -> Result<Option<Vec<u8>>, String> {
        let Some(path) = self.json["grass_atlas"].as_str() else { return Ok(None) };
        let file = self.dir.join(path);
        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        if file.extension().is_some_and(|e| e == "png") {
            // A PNG atlas goes through the writer's own DXT5 encoder, like the stage's atlas.
            let (w, h, rgba) =
                rbr_btb_writer::textures::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))?;
            return Ok(Some(rbr_btb_writer::textures::encode(true, w, h, rgba)));
        }
        Ok(Some(bytes))
    }

    /// A copy of the tree-set manifest `base` with this set's roles in place of its own, written under `cache`; its
    /// `asset_dir` made absolute and the set's model folders given relative to it. `None` when the set has no roles.
    pub fn manifest(&self, base: &Path, cache: &Path) -> Result<Option<PathBuf>, String> {
        let Some(roles) = self.json["tree_roles"].as_object().filter(|r| !r.is_empty()) else { return Ok(None) };
        let text = std::fs::read_to_string(base).map_err(|e| format!("{}: {e}", base.display()))?;
        let mut manifest: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", base.display()))?;
        let from = base.parent().ok_or("tree set: no folder")?;
        let assets = match manifest["asset_dir"].as_str() {
            Some(a) => from.join(a),
            None => return Err(format!("{}: no asset_dir to borrow beside", base.display())),
        };
        let assets = assets.canonicalize().map_err(|e| format!("{}: {e}", assets.display()))?;
        manifest["asset_dir"] = json!(assets.display().to_string());
        for (role, entries) in roles {
            let mut entries = entries.clone();
            for entry in entries.as_array_mut().ok_or("borrowed set: a tree role is not a list")? {
                let rel = entry["path"].as_str().ok_or("borrowed set: a tree entry has no path")?.to_owned();
                let model = self.dir.join(&rel).canonicalize().map_err(|e| format!("{rel}: {e}"))?;
                entry["path"] = json!(relative(&assets, &model));
            }
            manifest[role] = entries;
        }
        let out = cache.join("borrowed");
        std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let file = out.join(format!("tree-set-{}.json", self.name));
        let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(Some(file))
    }

    /// The `borrowed` list of `tm-build.json`: the assets of the given uses, with their source.
    pub fn used(&self, uses: &[&str]) -> Vec<Value> {
        let mut list: Vec<Value> = self
            .assets()
            .iter()
            .filter(|a| a["use"].as_str().is_some_and(|u| uses.contains(&u)))
            .map(|a| {
                let mut a = a.clone();
                a["path"] = json!(self.dir.join(a["path"].as_str().unwrap_or("")).display().to_string());
                a["note"] = json!("replace before publishing");
                a
            })
            .collect();
        list.sort_by_key(|a| a["path"].as_str().unwrap_or("").to_owned());
        list
    }
}

/// `to` as a path from the folder `from` (both absolute and without links).
fn relative(from: &Path, to: &Path) -> String {
    let (f, t): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let common = f.iter().zip(&t).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); f.len() - common];
    parts.extend(t[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rbr-borrowed-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_set_swaps_roles_into_a_copy_of_the_manifest_and_lists_what_it_uses() {
        let dir = folder("set");
        for sub in ["borrowed/comb/shrubs/a", "assets/sketchfab"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        std::fs::write(dir.join("borrowed/comb/shrubs/a/SOURCE.json"), r#"{"borrowed": true}"#).unwrap();
        std::fs::write(
            dir.join("borrowed/set.json"),
            r#"{"borrowed": true, "tree_roles": {"shrub": [{"path": "comb/shrubs/a"}]},
                "assets": [{"use": "trees", "path": "comb/shrubs/a", "source_stage": "Comb I"}]}"#,
        )
        .unwrap();
        std::fs::write(dir.join("assets/tree-set.json"), r#"{"asset_dir": "sketchfab", "shrub": [{"path": "old"}]}"#)
            .unwrap();
        let set = Set::load(&dir.join("borrowed/set.json")).unwrap();
        let made = set.manifest(&dir.join("assets/tree-set.json"), &dir.join("cache")).unwrap().unwrap();
        let manifest: Value = serde_json::from_str(&std::fs::read_to_string(made).unwrap()).unwrap();
        assert_eq!(manifest["shrub"][0]["path"], "../../borrowed/comb/shrubs/a");
        assert!(manifest["asset_dir"].as_str().unwrap().ends_with("assets/sketchfab"));
        assert_eq!(set.used(&["trees"]).len(), 1);
        assert!(set.used(&["ground"]).is_empty());
        assert!(set.grass_atlas().unwrap().is_none() && set.ground().is_none());
    }

    #[test]
    fn a_set_without_the_borrowed_mark_or_a_source_file_is_refused() {
        let dir = folder("refused");
        std::fs::write(dir.join("a.json"), "{}").unwrap();
        assert!(Set::load(&dir.join("a.json")).is_err());
        std::fs::write(dir.join("b.json"), r#"{"borrowed": true, "assets": [{"path": "x"}]}"#).unwrap();
        assert!(Set::load(&dir.join("b.json")).is_err());
    }

    #[test]
    fn paths_are_given_relative_to_the_asset_folder() {
        assert_eq!(relative(Path::new("/a/b/c"), Path::new("/a/d/e")), "../../d/e");
    }
}
