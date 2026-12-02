//! On Windows, the icon embedded in `rerbr.exe` (scripts/packaging/icon.ico). Everywhere, the built-in
//! co-driver pack zipped from `rbr-sound`'s sources (`sounds/codriver/`) into `builtin-pack.zip`, which the
//! launcher installs like a downloaded pack on first run (`codriver_packs::builtin`).

fn visit(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            visit(&path, root, out);
        } else {
            out.push(path.strip_prefix(root).unwrap().to_path_buf());
        }
    }
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap().replace('\\', "/");
    let root = std::path::PathBuf::from(format!("{manifest}/../rbr-sound/sounds/codriver"));
    println!("cargo::rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    visit(&root, &root, &mut files);
    let zip_path = format!("{}/builtin-pack.zip", std::env::var("OUT_DIR").unwrap());
    let zip_file = std::fs::File::create(&zip_path).unwrap();
    let mut zip = zip::ZipWriter::new(zip_file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .unix_permissions(0o644);
    for rel in &files {
        let name = rel.to_string_lossy().replace('\\', "/");
        println!("cargo::rerun-if-changed={}/{name}", root.display());
        zip.start_file(name, options).unwrap();
        let bytes = std::fs::read(root.join(rel)).unwrap();
        use std::io::Write;
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap();
    #[cfg(windows)]
    {
        let icon = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/packaging/icon.ico");
        println!("cargo::rerun-if-changed={icon}");
        winresource::WindowsResource::new().set_icon(icon).compile_for("rerbr").expect("rerbr.exe's icon resource");
    }
}
