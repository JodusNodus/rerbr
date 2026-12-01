//! The repo's `base/` tree, compiled into the binary: walks `../../base` (skipping
//! `README.md`) and generates a table of `(dos_path, include_bytes!(...))`, rebuilt
//! when `base/` changes. Paths mirror the game's DOS paths, archive members as loose
//! files at their member path (e.g. `Misc/prime.lsp`); looked up ignoring case, as the
//! game reads them ([`crate::embedded`]).

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let base = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("../../base");
    println!("cargo::rerun-if-changed={}", base.display());
    let mut files: Vec<(String, String)> = Vec::new();
    walk(&base, &base, &mut files);
    files.sort();
    let mut code = String::from(
        "/// The embedded base files: `(dos_path, bytes)`, `dos_path` in `base/`'s spelling.\n\
         pub const FILES: &[(&str, &[u8])] = &[\n",
    );
    for (dos, abs) in &files {
        code.push_str(&format!("    ({dos:?}, include_bytes!({abs:?})),\n"));
        println!("cargo::rerun-if-changed={abs}");
    }
    code.push_str("];\n");
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("embedded_base.rs"), code)
        .expect("write embedded_base.rs");
}

/// Every file under `base` into `files` (its `base/`-relative DOS path and absolute path),
/// skipping `README.md` (ours, not a game file).
fn walk(base: &std::path::Path, dir: &std::path::Path, files: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(base, &path, files);
        } else if path.is_file() && path.file_name().is_none_or(|n| n != "README.md") {
            let dos = path
                .strip_prefix(base)
                .expect("under base")
                .components()
                .map(|c| c.as_os_str().to_str().expect("UTF-8 base path"))
                .collect::<Vec<_>>()
                .join("\\");
            files.push((dos, path.to_str().expect("UTF-8 base path").to_owned()));
        }
    }
}
