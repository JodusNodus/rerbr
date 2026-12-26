//! What the stage's and the car's files held that a drive ran on ([`Fingerprint`]), kept beside its replay: the files
//! the physics reads and no others, by what is in them, so the same content gives the same fingerprint wherever it is
//! installed. The pictures, the sounds and the pacenotes of a stage or a car change neither.

use crate::boot::{self, Race};
use rbr_formats::car_pack::Pack;
use rbr_formats::{data::Data, stage_files};
use rbr_recording::replay::Fingerprint;
use sha2::{Digest, Sha256};
use std::path::Path;

/// The stage's files the boot reads (`crate::boot`, `crate::stage`).
const STAGE_FILES: [&str; 6] = ["col", "dls", "fnc", "lbs", "mat", "trk"];

/// A file by the name it is told apart by, and its bytes.
type File = (String, Vec<u8>);

/// The fingerprint of `stage` and of `race`'s car. `spec` is the car's own file (`--car-spec`); `ngp`, whether NGP's
/// car drives, which reads the archive's shared files too.
pub fn of(data: &Data, stage: &str, race: &Race, spec: Option<&Path>, ngp: bool) -> Result<Fingerprint, String> {
    Ok(Fingerprint { stage: digest(stage_files(data, stage)?), car: digest(car_files(data, race, spec, ngp)?) })
}

fn stage_files(data: &Data, stage: &str) -> Result<Vec<File>, String> {
    STAGE_FILES.iter().map(|ext| Ok(((*ext).to_owned(), stage_files::read(data, stage, ext)?))).collect()
}

/// The car's numbers (its spec, its pack, or its slot's folder in NGP's archive) and its model, whose shape it hits
/// things with.
fn car_files(data: &Data, race: &Race, spec: Option<&Path>, ngp: bool) -> Result<Vec<File>, String> {
    let mut files = match (spec, race.car_source.as_ref().and_then(|source| source.pack.as_ref())) {
        (Some(path), _) => {
            vec![("car.json".to_owned(), std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)]
        }
        (None, Some(pack)) => pack_files(pack)?,
        (None, None) => rbr_ngp_car::retail_files(&race.ngp_physics, &boot::retail_dir(race.car)?)?
            .into_iter()
            .map(|f| (f.name, f.bytes))
            .collect(),
    };
    files.push(("model".to_owned(), boot::car_model_bytes(data, race)?));
    if ngp {
        for name in boot::shared_physics_files(race) {
            files.push((name.clone(), boot::archive_bytes(data, race, "Root/physics.rbz", &name)?));
        }
    }
    Ok(files)
}

/// The pack's physics files: its text names the car, and changes no number.
fn pack_files(pack: &Pack) -> Result<Vec<File>, String> {
    Ok(pack.files()?.into_iter().filter(|(name, _)| name.to_ascii_lowercase().ends_with(".lsp")).collect())
}

/// The SHA-256 of `files`, in the order of their names, each its name, its length and its bytes. The names' case and
/// separators are the archive's own habit, so neither counts.
fn digest(files: Vec<File>) -> String {
    let mut files: Vec<File> =
        files.into_iter().map(|(name, bytes)| (name.replace('\\', "/").to_ascii_lowercase(), bytes)).collect();
    files.sort();
    let mut hash = Sha256::new();
    for (name, bytes) in &files {
        for part in [name.as_bytes(), bytes] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Which files are not the drive's any more: `None` when all are.
pub fn changed(drove: &Fingerprint, now: &Fingerprint) -> Option<&'static str> {
    match (drove.stage != now.stage, drove.car != now.car) {
        (false, false) => None,
        (true, false) => Some("the stage's files"),
        (false, true) => Some("the car's files"),
        (true, true) => Some("the stage's and the car's files"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> Vec<File> {
        list.iter().map(|(name, bytes)| ((*name).to_owned(), bytes.as_bytes().to_vec())).collect()
    }

    #[test]
    fn the_digest_is_of_what_the_files_hold() {
        let known = digest(files(&[("common.lsp", "a"), ("setups/d_gravel.lsp", "b")]));
        assert_eq!(known, digest(files(&[("Setups\\D_Gravel.LSP", "b"), ("common.lsp", "a")])));
        assert_ne!(known, digest(files(&[("common.lsp", "a"), ("setups/d_gravel.lsp", "c")])));
        // What one file ends with is not the next one's start.
        assert_ne!(digest(files(&[("a", "xb"), ("b", "")])), digest(files(&[("a", "x"), ("b", "b")])));
        // Kept beside every replay: another way of making it would tell every drive its files changed.
        assert_eq!(digest(Vec::new()), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn a_stage_is_known_by_its_files_wherever_it_is() {
        let root = std::env::temp_dir().join(format!("rerbr-fingerprint-{}", std::process::id()));
        let data = Data::new(root.clone(), None);
        let write = |folder: &str, col: &str| {
            let dir = root.join(folder);
            std::fs::create_dir_all(&dir).unwrap();
            for ext in STAGE_FILES {
                std::fs::write(dir.join(format!("track-101_O.{ext}")), if ext == "col" { col } else { ext }).unwrap();
            }
            std::fs::write(dir.join("track-101_O_textures.rbz"), folder).unwrap();
            digest(stage_files(&data, dir.join("track-101_O").to_str().unwrap()).unwrap())
        };
        let known = write("101-a", "col");
        assert_eq!(known, write("elsewhere", "col"));
        assert_ne!(known, write("101-a", "a rock moved"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_pack_is_known_by_its_physics_files() {
        let root = std::env::temp_dir().join(format!("rerbr-fingerprint-pack-{}", std::process::id()));
        std::fs::create_dir_all(root.join("setups")).unwrap();
        std::fs::write(root.join("common.lsp"), "a").unwrap();
        std::fs::write(root.join("setups/d_gravel.lsp"), "b").unwrap();
        let of = || digest(pack_files(&Pack::open(&root).unwrap()).unwrap());
        let known = of();
        std::fs::write(root.join("Car name"), "revision 2").unwrap();
        assert_eq!(known, of());
        std::fs::write(root.join("setups/d_gravel.lsp"), "c").unwrap();
        assert_ne!(known, of());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn changed_names_the_files_that_are_not_the_drives() {
        let of = |stage: &str, car: &str| Fingerprint { stage: stage.into(), car: car.into() };
        let drove = of("a", "b");
        assert_eq!(changed(&drove, &of("a", "b")), None);
        assert_eq!(changed(&drove, &of("x", "b")), Some("the stage's files"));
        assert_eq!(changed(&drove, &of("a", "x")), Some("the car's files"));
        assert_eq!(changed(&drove, &of("x", "x")), Some("the stage's and the car's files"));
    }
}
