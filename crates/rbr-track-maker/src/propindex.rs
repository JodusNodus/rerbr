//! The props library's index: `rbr-track-maker props-index --assets DIR --out DIR/props-index.json` scans the asset
//! folders for glTF and GLB models that carry a `SOURCE.json` (an asset's own, or the nearest folder above it), measures
//! each, and writes an [`rbr_stage_edits::Index`]. Only CC0 and CC-BY models are taken, and only those that load.
//!
//! Ids are `<source>/<asset>[/<sub>]` from the folder names: `polyhaven/barrel_03`,
//! Poly Haven's `lo/` copies stand in for the heavy 1k originals.
use crate::propmodel;
use rbr_stage_edits::{Index, Model, INDEX_VERSION as VERSION};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Folders never entered: sources, texture maps, previews, tools.
const SKIP_DIRS: &[&str] =
    &["src", "textures", "previews", "previews-online", "rbr-vanilla-previews", "tools", "wikimedia"];

/// Sources whose models are taken: photoscans only. Kenney, OpenGameArt and other stylised or cartoon packs are left out
/// (their folders may stay in the library; they are listed as skipped).
const SOURCES: &[&str] = &["polyhaven"];

/// Poly Haven assets that are trees, shrubs or kits of pieces: the tree set places the first, the second are not props.
const NOT_PROPS: &[(&str, &str)] = &[
    ("fir_tree", "a tree (placed by --trees)"),
    ("pine_tree", "a tree (placed by --trees)"),
    ("jacaranda", "a tree (placed by --trees)"),
    ("island_tree", "a tree (placed by --trees)"),
    ("tree_small", "a tree (placed by --trees)"),
    ("fir_sapling", "a tree (placed by --trees)"),
    ("shrub_", "a shrub (placed by --trees)"),
    ("modular_", "a kit of modular pieces, not a prop"),
    ("tree_thin", "a tree (placed by --trees)"),
    ("road-straight", "a road tile, not a prop"),
    (
        "lampposttrachcanbench",
        "one scene of a bench, bins, a lamp post and a control box; splitting scenes is not supported",
    ),
];

/// A source's SOURCE.json: what the index keeps of it.
#[derive(Clone, Debug)]
struct Source {
    licence: String,
    url: String,
    authors: Vec<String>,
    categories: Vec<String>,
}

/// A model file found, before it is loaded.
struct Found {
    file: PathBuf,
    source: Source,
}

/// Whether a licence line is CC0 or CC-BY (not share-alike, non-commercial or no-derivatives).
pub fn accepted(licence: &str) -> bool {
    let l = licence.to_lowercase();
    if l.contains("cc0") {
        return true;
    }
    let by = l.contains("cc by") || l.contains("cc-by");
    by && !["-nc", " nc", "-nd", " nd", "-sa", " sa"].iter().any(|x| l.contains(x))
}

fn read_source(dir: &Path) -> Option<Source> {
    let text = std::fs::read_to_string(dir.join("SOURCE.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let strings = |key: &str| -> Vec<String> {
        match &v[key] {
            Value::Array(a) => a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect(),
            Value::Object(o) => o.keys().cloned().collect(),
            _ => Vec::new(),
        }
    };
    Some(Source {
        licence: v["licence"].as_str().unwrap_or("").to_owned(),
        url: v["url"].as_str().unwrap_or("").to_owned(),
        authors: strings("authors"),
        categories: strings("categories"),
    })
}

fn is_model(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gltf") || e.eq_ignore_ascii_case("glb"))
}

fn model_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_model(p))
        .collect();
    files.sort();
    files
}

/// Every model file under `dir`, with the nearest SOURCE.json above it; a folder's `lo/` copies replace its own.
fn walk(dir: &Path, inherited: Option<&Source>, out: &mut Vec<Found>, notes: &mut Vec<String>) {
    let own = read_source(dir);
    let source = own.as_ref().or(inherited);
    let lo = model_files(&dir.join("lo"));
    let files = if lo.is_empty() { model_files(dir) } else { lo };
    for file in files {
        match source {
            Some(s) => out.push(Found { file, source: s.clone() }),
            None => notes.push(format!("{}: no SOURCE.json", file.display())),
        }
    }
    let mut dirs: Vec<PathBuf> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for d in dirs {
        let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "lo" || name.starts_with('.') || SKIP_DIRS.contains(&name) {
            continue;
        }
        walk(&d, source, out, notes);
    }
}

fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_owned()
}

/// A file stem without its resolution or `lo` suffix, as a slug.
fn stem_slug(file: &Path) -> String {
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let s = slug(stem);
    for suffix in ["_1k", "_lo", "_2k", "_4k"] {
        if let Some(t) = s.strip_suffix(suffix) {
            return t.to_owned();
        }
    }
    s
}

/// `<source>/<asset>[/<sub>]` from the file's folders under `assets`: the folders but `selected` and `lo`, then the file's
/// stem when it says more than the last folder.
fn id_of(assets: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(assets).unwrap_or(file);
    let mut parts: Vec<String> = rel
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .map(|c| slug(&c.as_os_str().to_string_lossy()))
        .filter(|c| c != "selected" && c != "lo")
        .collect();
    let stem = stem_slug(file);
    if parts.last() != Some(&stem) {
        parts.push(stem);
    }
    parts.join("/")
}

/// `log_stackLarge` as `Log stack large`.
fn humanise(text: &str) -> String {
    let mut out = String::new();
    let mut last_lower = false;
    for c in text.chars() {
        let word = c == '_' || c == '-' || c == ' ';
        if word {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
        } else {
            if c.is_uppercase() && last_lower {
                out.push(' ');
            }
            out.push(c.to_ascii_lowercase());
        }
        last_lower = c.is_lowercase() || c.is_ascii_digit();
    }
    let out = out.trim().to_owned();
    let mut chars = out.chars();
    chars.next().map(|f| f.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// The display name: the asset's own spelling (its folder, or the file's stem where that says more), with the pack's in
/// brackets for the packs that hold many.
fn name_of(assets: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(assets).unwrap_or(file);
    let folders: Vec<String> = rel
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .filter(|c| c != "selected" && c != "lo")
        .collect();
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = ["_1k", "_lo"].iter().find_map(|x| stem.strip_suffix(x)).unwrap_or(&stem).to_owned();
    let asset = match folders.last() {
        Some(f) if slug(f) == slug(&stem) => f.clone(),
        _ => stem,
    };
    match folders.len() {
        0..=2 => humanise(&asset),
        _ => humanise(&asset),
    }
}

/// The editor's grouping of a model, from its id and its source's own categories.
pub fn category_of(id: &str, source_categories: &[String]) -> &'static str {
    let key = format!("{id} {}", source_categories.join(" ")).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| key.contains(w));
    if has(&["cow", "sheep", "animal"]) {
        "animals"
    } else if has(&[
        "car-kit/cone",
        "construction",
        "cone",
        "road_barrier",
        "barrier",
        "dumpster",
        "road-sign",
        "roadworks",
    ]) {
        if has(&["road-sign"]) {
            "signs"
        } else {
            "roadworks"
        }
    } else if has(&["sedan", "hatchback", "van", "pickup", "truck", "bus", "delivery", "car-kit", "vehicle", "tractor"])
    {
        "vehicles"
    } else if has(&["signpost", "/sign", "nature-kit/sign"]) {
        "signs"
    } else if has(&[
        "bench",
        "table",
        "lamp",
        "trash",
        "bin",
        "hydrant",
        "mailbox",
        "light",
        "lantern",
        "seating",
        "furniture",
        "street",
    ]) {
        "furniture"
    } else if has(&[
        "barrel", "crate", "tyre", "tire", "propane", "compost", "bale", "cart", "fence", "gate", "farm", "hedge",
    ]) {
        "farm"
    } else if has(&["rock", "stone", "boulder", "stump", "trunk", "log", "branch", "tree", "nature"]) {
        "nature"
    } else {
        "misc"
    }
}

fn short_licence(licence: &str) -> String {
    licence.split(" (").next().unwrap_or(licence).trim().to_owned()
}

fn credit_of(source: &Source) -> String {
    let who = if source.authors.is_empty() { "unknown author".to_owned() } else { source.authors.join(", ") };
    let site = if source.url.contains("polyhaven") { "Poly Haven" } else { "" };
    let licence = short_licence(&source.licence);
    if site.is_empty() {
        format!("{who} ({licence})")
    } else {
        format!("{who}, {site} ({licence})")
    }
}

/// What `scan` left out and why, and the index.
pub struct Scan {
    pub index: Index,
    pub skipped: Vec<String>,
}

/// The library under `assets`, its model paths relative to `index_folder`.
pub fn scan(assets: &Path, index_folder: &Path) -> Result<Scan, String> {
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    walk(assets, None, &mut found, &mut skipped);
    let mut models: Vec<Model> = Vec::new();
    for Found { file, source } in found {
        let id = id_of(assets, &file);
        if !SOURCES.contains(&id.split('/').next().unwrap_or("")) {
            skipped.push(format!("{id}: source is not on the allowlist (photoscans only)"));
            continue;
        }
        let asset = id.rsplit('/').next().unwrap_or(&id).to_owned();
        if let Some((_, why)) = NOT_PROPS.iter().find(|(p, _)| asset.starts_with(p)) {
            skipped.push(format!("{id}: {why}"));
            continue;
        }
        if !accepted(&source.licence) {
            skipped.push(format!("{id}: licence {:?} is not CC0 or CC-BY", source.licence));
            continue;
        }
        if models.iter().any(|m| m.id == id) {
            skipped.push(format!("{id}: {} repeats the id", file.display()));
            continue;
        }
        let raw = match propmodel::bake(&file, 1.) {
            Ok(b) => b,
            Err(e) => {
                skipped.push(format!("{id}: {e}"));
                continue;
            }
        };
        // Poly Haven models are in metres.
        let unit = 1.;
        let size = raw.size.map(|v| (v * 1000.).round() / 1000.);
        let path = file.strip_prefix(index_folder).map_or_else(|_| file.clone(), Path::to_path_buf);
        let collides = size[0].max(size[1]) >= 0.3 && size[2] >= 0.25 && !id.contains("branches");
        models.push(Model {
            category: category_of(&id, &source.categories).to_owned(),
            name: name_of(assets, &file),
            path: path.to_string_lossy().into_owned(),
            unit,
            size,
            collides,
            licence: short_licence(&source.licence),
            credit: credit_of(&source),
            url: source.url.clone(),
            id,
        });
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Scan { index: Index { version: VERSION, models }, skipped })
}

/// The `props-index` command.
pub fn command(args: impl Iterator<Item = String>) -> Result<(), String> {
    let (mut assets, mut out) = (None::<PathBuf>, None::<PathBuf>);
    let mut args = args;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag}: no value"))?;
        match flag.as_str() {
            "--assets" => assets = Some(value.into()),
            "--out" => out = Some(value.into()),
            _ => return Err(format!("props-index: unknown option {flag}")),
        }
    }
    let assets = assets.ok_or("props-index: --assets DIR is required")?;
    let out = out.unwrap_or_else(|| assets.join("props-index.json"));
    let folder = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let scan = scan(&assets, folder)?;
    for line in &scan.skipped {
        eprintln!("skipped {line}");
    }
    let text = serde_json::to_string_pretty(&scan.index).map_err(|e| e.to_string())?;
    std::fs::write(&out, text + "\n").map_err(|e| format!("{}: {e}", out.display()))?;
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for m in &scan.index.models {
        *counts.entry(&m.category).or_default() += 1;
    }
    println!("{}: {} models, {} skipped", out.display(), scan.index.models.len(), scan.skipped.len());
    for (category, n) in counts {
        println!("  {category}: {n}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gltf::tests::{temp_dir, triangle_glb};

    const TRI: [[f32; 3]; 3] = [[0., 0., 0.], [2., 0., 0.], [0., 3., 0.]];

    fn model(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, triangle_glb(TRI, None, "{}", r#"[{"mesh":0}]"#)).unwrap();
    }

    fn source(dir: &Path, licence: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let text =
            format!(r#"{{"licence":"{licence}","url":"https://polyhaven.com/a/x","authors":{{"A. Artist":"All"}}}}"#);
        std::fs::write(dir.join("SOURCE.json"), text).unwrap();
    }

    #[test]
    fn licences_are_cc0_or_cc_by_only() {
        for ok in ["CC0 1.0 (Poly Haven)", "CC BY 4.0", "CC-BY 3.0 (Someone)"] {
            assert!(accepted(ok), "{ok}");
        }
        for no in ["CC BY-NC 4.0", "CC-BY-SA 4.0", "CC BY-ND", "Public domain", "All rights reserved", ""] {
            assert!(!accepted(no), "{no}");
        }
    }

    #[test]
    fn a_library_folder_becomes_an_index_of_what_loads() {
        let root = temp_dir("index");
        // A Poly Haven asset with a lo copy (preferred over the original), its own SOURCE.json.
        source(&root.join("polyhaven/park_bench"), "CC0 1.0 (Poly Haven)");
        model(&root.join("polyhaven/park_bench/park_bench_1k.glb"));
        model(&root.join("polyhaven/park_bench/lo/park_bench_lo.glb"));
        // A pack: one SOURCE.json above its assets, the asset's folder under it (a Poly Haven-style source here).
        source(&root.join("polyhaven/pack"), "CC0 1.0 (Poly Haven)");
        model(&root.join("polyhaven/pack/selected/sedan/sedan.glb"));
        model(&root.join("polyhaven/pack/selected/traffic_cone/traffic_cone.glb"));
        // Stylised packs are not on the source allowlist.
        source(&root.join("kenney/car-kit"), "CC0 1.0 (Kenney)");
        model(&root.join("kenney/car-kit/selected/tractor/tractor.glb"));
        // Left out: a tree, a share-alike asset, a file that does not parse, a model without any SOURCE.json.
        source(&root.join("polyhaven/fir_tree_02"), "CC0 1.0 (Poly Haven)");
        model(&root.join("polyhaven/fir_tree_02/fir_tree_02_1k.glb"));
        source(&root.join("polyhaven/sa_rock"), "CC BY-SA 4.0");
        model(&root.join("polyhaven/sa_rock/sa_rock_1k.glb"));
        source(&root.join("polyhaven/broken"), "CC0 1.0");
        std::fs::write(root.join("polyhaven/broken/broken_1k.glb"), b"glTF not really").unwrap();
        model(&root.join("loose/stray.glb"));
        // Textures and sources are never entered.
        model(&root.join("kenney/car-kit/src/Models/hidden.glb"));

        let scan = scan(&root, &root).unwrap();
        let ids: Vec<&str> = scan.index.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["polyhaven/pack/sedan", "polyhaven/pack/traffic_cone", "polyhaven/park_bench"]);
        let bench = scan.index.get("polyhaven/park_bench").unwrap();
        assert_eq!(bench.path, "polyhaven/park_bench/lo/park_bench_lo.glb");
        assert_eq!((bench.category.as_str(), bench.name.as_str()), ("furniture", "Park bench"));
        assert_eq!(bench.size, [2., 0., 3.]);
        assert!(
            bench.credit.contains("A. Artist") && bench.credit.contains("Poly Haven") && bench.licence == "CC0 1.0"
        );
        assert_eq!(scan.index.get("polyhaven/pack/sedan").unwrap().category, "vehicles");
        assert_eq!(scan.index.get("polyhaven/pack/traffic_cone").unwrap().category, "roadworks");
        let why = scan.skipped.join("\n");
        for expected in [
            "fir_tree_02: a tree",
            "sa_rock: licence",
            "broken: ",
            "stray.glb: no SOURCE.json",
            "kenney/car-kit/tractor: source is not on the allowlist",
        ] {
            assert!(why.contains(expected), "{expected} in\n{why}");
        }
        assert_eq!(scan.skipped.len(), 5);
        // The index survives its own JSON.
        let text = serde_json::to_string(&scan.index).unwrap();
        assert_eq!(Index::from_json(&text).unwrap(), scan.index);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn names_are_readable() {
        assert_eq!(humanise("log_stackLarge"), "Log stack large");
        assert_eq!(
            id_of(Path::new("/a"), Path::new("/a/polyhaven/Barrel_01/lo/Barrel_01_lo.gltf")),
            "polyhaven/barrel_01"
        );
    }
}
