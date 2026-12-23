//! The built-in cars: each folder `data/cars/<id>/` with a `Cars/` subfolder, its `car.json` and everything under
//! `Cars/` and `Engine/`, deflated into `builtin-cars.zip` under `<id>/`, with an `<id> <version>` line per car in
//! `builtin-cars.txt`, the version a hash of the car's embedded file names and bytes.

use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn visit(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) {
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
    let (manifest, out) = (std::env::var("CARGO_MANIFEST_DIR").unwrap(), std::env::var("OUT_DIR").unwrap());
    let cars = PathBuf::from(format!("{manifest}/../../data/cars"));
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
        let mut files = vec![PathBuf::from("car.json")];
        visit(&root.join("Cars"), &root, &mut files);
        if root.join("Engine").is_dir() {
            visit(&root.join("Engine"), &root, &mut files);
        }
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
