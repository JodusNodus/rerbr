//! Every RSF pack through the car and back (`RBR_RSF`; skipped without it).

use rbr_car_spec::car::Car;
use rbr_formats::lsp::{parse as lsp_parse, Node};
use rbr_ngp_car::scan::{atof, is_number};
use rbr_ngp_car::{export, import, init_nodes, read_dir, PackFile, SURFACES};
use std::path::PathBuf;

fn packs() -> Option<Vec<PathBuf>> {
    let root = PathBuf::from(std::env::var_os("RBR_RSF")?).join("rsfdata/cars");
    let mut dirs: Vec<PathBuf> =
        std::fs::read_dir(root).ok()?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.is_dir()).collect();
    dirs.sort();
    (!dirs.is_empty()).then_some(dirs)
}

/// How a file differs from its original: nothing, only in white space and the text of numbers the physics reads the same
/// (`Ok`), or really (`Err` with the first difference).
fn compare(a: &PackFile, b: &PackFile) -> Result<bool, String> {
    if a.bytes == b.bytes {
        return Ok(true);
    }
    let (ta, tb) = (String::from_utf8_lossy(&a.bytes), String::from_utf8_lossy(&b.bytes));
    let (wa, wb): (Vec<&str>, Vec<&str>) = (ta.split_whitespace().collect(), tb.split_whitespace().collect());
    if wa.len() != wb.len() {
        return Err(format!("{}: {} tokens against {}", a.name, wa.len(), wb.len()));
    }
    for (x, y) in wa.iter().zip(&wb) {
        let same = x == y || (is_number(x) && is_number(y) && atof(x).to_bits() == atof(y).to_bits());
        if !same {
            return Err(format!("{}: `{x}` against `{y}`", a.name));
        }
    }
    Ok(false)
}

/// The spec-built trees are the pack's parsed files: same tree, and every atom pair equal or both numbers the
/// physics reads as the same `f32` (`atof`'s bits). Returns the number of atoms compared.
fn same_init_input(a: &[Node], b: &[Node], what: &str) -> Result<usize, String> {
    fn nodes(a: &Node, b: &Node, what: &str, count: &mut usize) -> Result<(), String> {
        match (a, b) {
            (Node::Atom(x), Node::Atom(y)) => {
                *count += 1;
                if x == y || (is_number(x) && is_number(y) && atof(x).to_bits() == atof(y).to_bits()) {
                    Ok(())
                } else {
                    Err(format!("{what}: `{x}` against `{y}`"))
                }
            }
            (Node::Quoted(x), Node::Quoted(y)) if x == y => Ok(()),
            (Node::List(xs), Node::List(ys)) if xs.len() == ys.len() => {
                xs.iter().zip(ys).try_for_each(|(x, y)| nodes(x, y, what, count))
            }
            _ => Err(format!("{what}: different items")),
        }
    }
    if a.len() != b.len() {
        return Err(format!("{what}: {} items against {}", a.len(), b.len()));
    }
    let mut count = 0;
    a.iter().zip(b).try_for_each(|(x, y)| nodes(x, y, what, &mut count))?;
    Ok(count)
}

/// Step 3 (`notes/car-model.md`): the init trees built from the spec (through JSON, as `--car-spec` reads it) are
/// exactly the pack's parsed files, for every surface — `common.lsp`, `<surface>.lsp`, `r_<surface>.lsp` and
/// `setups/d_<surface>.lsp` — for the installed packs as folders and as zips.
#[test]
fn spec_init_nodes_match_the_pack_on_every_surface() {
    let Some(root) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("RBR_RSF unset: skipped");
        return;
    };
    let cars = root.join("rsfdata/cars");
    let mut all: Vec<(String, Vec<PackFile>)> = Vec::new();
    for dir in packs().unwrap_or_default() {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        all.push((name, read_dir(&dir).unwrap()));
    }
    if let Ok(list) = std::fs::read_dir(&cars) {
        for e in list.flatten() {
            let path = e.path();
            if path.extension().is_some_and(|x| x == "zip") {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let files = rbr_formats::car_pack::Pack::open(&path)
                    .and_then(|p| p.files())
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                all.push((name, files.into_iter().map(|(name, bytes)| PackFile { name, bytes }).collect()));
            }
        }
    }
    let (mut files, mut atoms) = (0, 0);
    for (name, pack) in &all {
        let done = import(name, pack).unwrap_or_else(|e| panic!("{name}: {e}"));
        let car = Car::from_json(&done.car.to_json()).unwrap();
        for surface in SURFACES {
            let built = init_nodes(&car, surface).unwrap_or_else(|e| panic!("{name} {surface}: {e}"));
            assert_eq!(built.len(), 4, "{name} {surface}: the init takes four files");
            for (fname, tree) in &built {
                let original = pack
                    .iter()
                    .find(|o| o.name.eq_ignore_ascii_case(fname))
                    .unwrap_or_else(|| panic!("{name}: no {fname} in the pack"));
                let parsed = lsp_parse(&String::from_utf8_lossy(&original.bytes))
                    .unwrap_or_else(|e| panic!("{name} {fname}: {e}"));
                atoms += same_init_input(&parsed, tree, &format!("{name} {surface}: {fname}"))
                    .unwrap_or_else(|e| panic!("{e}"));
                files += 1;
            }
        }
    }
    eprintln!("{} packs x {} surfaces: {files} init trees, {atoms} atoms bit-equal", all.len(), SURFACES.len());
}

#[test]
fn every_rsf_pack_round_trips() {
    let Some(packs) = packs() else {
        eprintln!("RBR_RSF unset: skipped");
        return;
    };
    let (mut identical, mut files, mut unclaimed) = (0, 0, 0);
    for dir in &packs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let pack = read_dir(dir).unwrap();
        let done = import(&name, &pack).unwrap_or_else(|e| panic!("{name}: {e}"));
        unclaimed += done.report.unclaimed.len();
        // The three groups: the geometry (and its rest pose), the diffs, the setup ranges.
        for w in 0..4 {
            let s = &done.car.suspension[w];
            assert!(s.lower_arm_pivot.is_some() && !s.top_mounts.is_empty(), "{name}: wheel {w}'s geometry");
            let pose = s.at_init.as_ref().unwrap_or_else(|| panic!("{name}: wheel {w} has no rest pose"));
            assert!(pose.camber.abs() < 0.2 && pose.toe.abs() < 0.2, "{name}: wheel {w} {pose:?}");
            assert!((pose.hub[2] - pose.contact[2] - done.car.tyre_radius.unwrap()).abs() < 1e-9);
        }
        assert!(
            done.car.driveline.diffs.rear.kind.is_some() || done.car.driveline.diffs.front.kind.is_some(),
            "{name}"
        );
        assert!(done.car.setup.contains_key("corners.LF.spring_rate"), "{name}: setup ranges");
        assert!(done.car.driveline.gear_engage_time.is_some(), "{name}: shift times");
        // Through JSON as a file would be.
        let car = Car::from_json(&done.car.to_json()).unwrap();
        assert_eq!(car, done.car, "{name}: the car changes through JSON");
        let back = export(&car).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back.len(), pack.len(), "{name}: files");
        for (a, b) in pack.iter().zip(&back) {
            assert_eq!(a.name, b.name);
            files += 1;
            identical += compare(a, b).unwrap_or_else(|e| panic!("{name}: {e}")) as usize;
        }
    }
    eprintln!(
        "{} packs, {files} files, {identical} byte-identical, {unclaimed} slots left in the namespace",
        packs.len()
    );
}
