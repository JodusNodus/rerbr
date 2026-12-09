//! The NGP cars installed, as a population to learn what a pack holds besides what the AC car defines. No single car
//! is a donor: a synthesized pack takes each key from the median of the few installed cars nearest in size with the
//! same drive layout and gear count (`synth`). Nothing of the corpus is stored or committed; it is read from the
//! player's install when a car is converted.
use crate::tree::Block;
use rbr_formats::car_pack::Pack;
use rbr_formats::car_specs::{CarSpecs, Drive};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];

/// The files of a pack the conversion writes.
pub fn file_names() -> Vec<String> {
    let mut v = vec!["common.lsp".to_owned()];
    for s in SURFACES {
        v.extend([format!("{s}.lsp"), format!("r_{s}.lsp"), format!("setups/d_{s}.lsp")]);
    }
    v
}

pub struct Peer {
    pub name: String,
    pub specs: CarSpecs,
    /// Gear slots in `r_tarmac.lsp`'s `Gears` (reverse, neutral and the gears).
    pub gear_slots: usize,
    pub files: BTreeMap<String, Block>,
}

fn gear_slots(r_tarmac: &Block) -> Option<usize> {
    fn find(b: &Block, key: &str) -> Option<usize> {
        b.items.iter().find_map(|i| match i {
            crate::tree::Item::Entry { key: k, values } if k == key => values.first()?.parse().ok(),
            crate::tree::Item::Child(c) => find(c, key),
            _ => None,
        })
    }
    find(r_tarmac, "Gears")
}

fn load_pack(pack: &Pack) -> Result<Peer, String> {
    // A folder's whole name (`BMW M3 E30 Gr. A Rally Spec (Assetto Corsa)` has a dot); a zip's without `.zip`.
    let path = pack.path();
    let name = if path.is_dir() { path.file_name() } else { path.file_stem() };
    let name = name.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let text = |f: &str| pack.read(f).map(|b| String::from_utf8_lossy(&b).into_owned());
    let specs = CarSpecs::parse(&text("common.lsp")?, &text("r_tarmac.lsp")?).ok_or("no NGP engine keys")?;
    let mut files = BTreeMap::new();
    for f in file_names() {
        files.insert(f.clone(), Block::parse(&text(&f)?).map_err(|e| format!("{f}: {e}"))?);
    }
    let gear_slots = gear_slots(&files["r_tarmac.lsp"]).ok_or("no Gears")?;
    Ok(Peer { name, specs, gear_slots, files })
}

/// Every pack directly under `dirs` (a folder with `common.lsp`, or a `.zip`; a folder wins over its zip) that is an
/// NGP car with all the files. Packs that do not load are skipped and listed in the second value.
pub fn load(dirs: &[PathBuf]) -> (Vec<Peer>, Vec<String>) {
    let (mut peers, mut skipped) = (Vec::new(), Vec::new());
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in &entries {
            let is_zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
            if (path.is_dir() && !path.join("common.lsp").is_file()) || (!path.is_dir() && !is_zip) {
                continue;
            }
            if is_zip && path.with_extension("").is_dir() {
                continue;
            }
            match Pack::open(path).and_then(|p| load_pack(&p)) {
                Ok(peer) if !peers.iter().any(|q: &Peer| q.name == peer.name) => peers.push(peer),
                Ok(_) => {}
                Err(e) => skipped.push(format!("{}: {e}", path.display())),
            }
        }
    }
    (peers, skipped)
}

pub fn drive_matches(a: Drive, b: Drive) -> bool {
    a == b
}

pub fn default_dirs(rsf: Option<&Path>) -> Vec<PathBuf> {
    rsf.map(|r| vec![r.join("rsfdata/cars")]).unwrap_or_default()
}
