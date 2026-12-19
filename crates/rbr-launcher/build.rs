//! On Windows, the icon embedded in `rerbr.exe` (scripts/packaging/icon.ico). Everywhere, the built-in
//! co-driver pack zipped from `rbr-sound`'s sources (`sounds/codriver/`) into `builtin-pack.zip`, which the
//! launcher installs like a downloaded pack on first run (`codriver_packs::builtin`). And the built-in cars: each
//! folder `data/cars/<id>/` with a `Cars/` subfolder, its `car.json` and everything under `Cars/`, deflated into
//! `builtin-cars.zip` under `<id>/`, with `builtin-cars.txt` naming each car's version (a hash of its embedded
//! files; `builtin_cars`).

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

/// The built-in cars (`data/cars/<id>/` with a `Cars/` folder): the archive of `<id>/car.json` and `<id>/Cars/...`
/// in `OUT_DIR`, and `builtin-cars.txt` with an `<id> <version>` line per car, the version a hash of the car's
/// embedded file names and bytes.
fn builtin_cars(manifest: &str, out: &str) {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    let cars = std::path::PathBuf::from(format!("{manifest}/../../data/cars"));
    println!("cargo::rerun-if-changed={}", cars.display());
    let mut ids: Vec<String> = std::fs::read_dir(&cars)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| e.path().join("Cars").is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    let zip_file = std::fs::File::create(format!("{out}/builtin-cars.zip")).unwrap();
    let mut zip = zip::ZipWriter::new(zip_file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);
    let mut versions = String::new();
    for id in &ids {
        let root = cars.join(id);
        let mut files = vec![std::path::PathBuf::from("car.json")];
        visit(&root.join("Cars"), &root, &mut files);
        let mut hash = Sha256::new();
        for rel in &files {
            let name = rel.to_string_lossy().replace('\\', "/");
            let path = root.join(rel);
            println!("cargo::rerun-if-changed={}", path.display());
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("built-in car {id}: {}: {e}", path.display()));
            hash.update(name.as_bytes());
            hash.update([0]);
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(&bytes);
            zip.start_file(format!("{id}/{name}"), options).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        let digest: String = hash.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
        versions.push_str(&format!("{id} {digest}\n"));
    }
    zip.finish().unwrap();
    std::fs::write(format!("{out}/builtin-cars.txt"), versions).unwrap();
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
    builtin_cars(&manifest, &std::env::var("OUT_DIR").unwrap());
    #[cfg(windows)]
    {
        let icon = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/packaging/icon.ico");
        println!("cargo::rerun-if-changed={icon}");
        winresource::WindowsResource::new().set_icon(icon).compile_for("rerbr").expect("rerbr.exe's icon resource");
    }
}
