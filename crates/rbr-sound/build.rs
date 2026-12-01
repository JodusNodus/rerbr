//! A registry of the built-in co-driver pack's embedded sources (`sounds/codriver/`): one `include_bytes!` per
//! file, keyed by its `/`-separated path relative to `sounds/codriver/`. Rebuilt when any source changes, so the
//! binary always embeds the pack exactly as it sits in the tree.

fn visit(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            visit(&path, root, out);
        } else {
            out.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap().replace('\\', "/");
    let root = std::path::PathBuf::from(format!("{manifest}/sounds/codriver"));
    println!("cargo::rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    visit(&root, &root, &mut files);
    let mut registry = String::from("// Built by build.rs from sounds/codriver/. Do not edit.\n");
    registry.push_str("pub static FILES: &[(&str, &[u8])] = &[\n");
    for rel in &files {
        println!("cargo::rerun-if-changed={}/sounds/codriver/{rel}", manifest);
        registry.push_str(&format!("    (\"{rel}\", include_bytes!(\"{manifest}/sounds/codriver/{rel}\")),\n"));
    }
    registry.push_str("];\n");
    std::fs::write(format!("{}/codriver_registry.rs", std::env::var("OUT_DIR").unwrap()), registry).unwrap();
}
