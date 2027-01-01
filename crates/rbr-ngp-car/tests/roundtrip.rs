//! Every pack in `RBR_CAR_PACKS` (`:`-separated folders holding pack folders and zips; skipped without it)
//! through the car and back, and its spec's init trees against its own parsed files.

use rbr_car_spec::car::Car;
use rbr_formats::lsp::{atof, parse as lsp_parse, Node};
use rbr_ngp_car::scan::is_number;
use rbr_ngp_car::{export, import, init_nodes, read_dir, PackFile, SURFACES};

/// Every pack under `RBR_CAR_PACKS`: `(folder name, files)` per pack folder and per zip, sorted by name.
fn pack_folders() -> Option<Vec<(String, Vec<PackFile>)>> {
    let var = std::env::var_os("RBR_CAR_PACKS")?;
    let mut all = Vec::new();
    for root in std::env::split_paths(&var) {
        let mut entries: Vec<_> = std::fs::read_dir(&root).ok()?.filter_map(|e| Some(e.ok()?.path())).collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                all.push((name, read_dir(&path).unwrap()));
            } else if path.extension().is_some_and(|x| x == "zip") {
                let files = rbr_formats::car_pack::Pack::open(&path)
                    .and_then(|p| p.files())
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                all.push((name, files.into_iter().map(|(name, bytes)| PackFile { name, bytes }).collect()));
            }
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    (!all.is_empty()).then_some(all)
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

/// The init trees built from the spec (through JSON, as `--car-spec` reads it) are
/// exactly the pack's parsed files, for every surface — `common.lsp`, `<surface>.lsp`, `r_<surface>.lsp` and
/// `setups/d_<surface>.lsp` — for the installed packs as folders and as zips.
#[test]
fn spec_init_nodes_match_the_pack_on_every_surface() {
    let Some(all) = pack_folders() else {
        eprintln!("RBR_CAR_PACKS unset: skipped");
        return;
    };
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
fn every_pack_round_trips() {
    let Some(packs) = pack_folders() else {
        eprintln!("RBR_CAR_PACKS unset: skipped");
        return;
    };
    let (mut identical, mut files, mut unclaimed) = (0, 0, 0);
    for (name, pack) in &packs {
        let done = import(name, pack).unwrap_or_else(|e| panic!("{name}: {e}"));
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

/// The strut-rate factors (`k_element = k_ngp x MR / c`) are sane on every surface, the hub offset puts the
/// wheel centre where NGP's hub position is (`at_init.hub + hub_offset x spin_axis`, the axle pointing out on both
/// sides), and the knuckle points the import derives close the linkage (the tie rod's length, the strut length from
/// the ball joint along the slide axis being the rest length).
#[test]
fn strut_rate_factors_hub_offsets_and_knuckle_points() {
    let Some(packs) = pack_folders() else {
        eprintln!("RBR_CAR_PACKS unset: skipped");
        return;
    };
    let (mut lo, mut hi, mut asym, mut worst_len) = (f64::MAX, 0.0f64, 0.0f64, 0.0f64);
    for (name, pack) in packs.iter().filter(|p| !p.0.ends_with(".zip")) {
        let factors = rbr_ngp_car::strut_rates::factors(pack);
        assert!(factors.contains_key("tarmac"), "{name}: no tarmac factors");
        for (s, f) in &factors {
            for x in f {
                assert!((0.9..1.6).contains(x), "{name} {s}: factor {f:?}");
                lo = lo.min(*x);
                hi = hi.max(*x);
            }
            asym = asym.max((f[0] - f[1]).abs()).max((f[2] - f[3]).abs());
        }
        let car = import(name, pack).unwrap().car;
        let centres = rbr_ngp_car::wheel_centres_at_init(pack);
        for (w, want) in centres.iter().enumerate() {
            let p = car.suspension[w].at_init.as_ref().unwrap();
            let off = car.tyres[w / 2].hub_offset.unwrap_or_else(|| panic!("{name}: no hub offset"));
            let centre: Vec<f64> = (0..3).map(|i| p.hub[i] + off * p.spin_axis[i]).collect();
            let want = want.unwrap();
            let miss = (0..3).map(|i| (centre[i] - want[i]).abs()).fold(0.0, f64::max);
            assert!(miss < 1e-5, "{name} {w}: centre {centre:?} against NGP's {want:?}");
            let (b, z, r) = (p.lower_ball_joint.unwrap(), p.strut_slide_axis.unwrap(), p.tie_rod_outer.unwrap());
            let s = &car.suspension[w];
            let rack = s.rack_end.unwrap();
            let rod = ((r[0] - rack[0]).powi(2) + (r[1] - rack[1]).powi(2) + (r[2] - rack[2]).powi(2)).sqrt();
            assert!((rod - s.tie_rod_length.unwrap()).abs() < 1e-4, "{name} {w}: tie rod {rod}");
            let top = s.top_mounts[s.top_mount_choice.unwrap_or(0.0) as usize];
            let along: f64 = (0..3).map(|i| (top[i] - b[i]) * z[i]).sum();
            let c = &car.corners[w];
            let rest =
                s.platform_height.unwrap() + 0.67 * c.droop_stop_length.unwrap() + 0.33 * c.bump_stop_length.unwrap();
            assert!((along - rest).abs() < 1e-3, "{name} {w}: strut length {along} against rest {rest}");
            worst_len = worst_len.max((along - rest).abs());
        }
    }
    eprintln!("strut-rate factors {lo:.4}..{hi:.4}, largest left/right difference {asym:.2e}, strut length at rest within {worst_len:.2e} m");
}

/// Every surface's rest pose is its own files': the tie rod and the strut's length at rest close on the core's figures
/// for that surface, not on tarmac's.
#[test]
fn every_surface_s_rest_pose_closes_on_its_own_links_and_stops() {
    let Some(packs) = pack_folders() else {
        eprintln!("RBR_CAR_PACKS unset: skipped");
        return;
    };
    for (name, pack) in &packs {
        let car = import(name, pack).unwrap().car;
        for surface in SURFACES {
            let car = car.resolve(car.variant_for(surface), car.default_setup_for(surface)).unwrap();
            for (w, (s, c)) in car.suspension.iter().zip(&car.corners).enumerate() {
                let p = s.at_init.as_ref().unwrap();
                let (b, z, r) = (p.lower_ball_joint.unwrap(), p.strut_slide_axis.unwrap(), p.tie_rod_outer.unwrap());
                let rack = s.rack_end.unwrap();
                let rod = (0..3).map(|i| (r[i] - rack[i]).powi(2)).sum::<f64>().sqrt();
                assert!((rod - s.tie_rod_length.unwrap()).abs() < 1e-4, "{name} {surface} {w}: tie rod {rod}");
                let top = s.top_mounts[s.top_mount_choice.unwrap_or(0.0) as usize];
                let along: f64 = (0..3).map(|i| (top[i] - b[i]) * z[i]).sum();
                let rest = s.platform_height.unwrap()
                    + 0.67 * c.droop_stop_length.unwrap()
                    + 0.33 * c.bump_stop_length.unwrap();
                assert!((along - rest).abs() < 1e-3, "{name} {surface} {w}: strut {along} against rest {rest}");
            }
        }
    }
}

/// An imported car stands as high on its springs as its pack does on NGP, whose springs carry the hubs too: left at the
/// pack's free length, it hung up to 21 mm further out of its struts.
#[test]
fn an_imported_car_stands_on_its_struts_where_its_pack_does() {
    let Some(packs) = pack_folders() else {
        eprintln!("RBR_CAR_PACKS unset: skipped");
        return;
    };
    for (name, pack) in &packs {
        let spec = import(name, pack).unwrap().car;
        let (factors, ratios) =
            (rbr_ngp_car::strut_rates::factors(pack), rbr_ngp_car::strut_rates::motion_ratios(pack));
        for surface in SURFACES {
            let car = spec.resolve(spec.variant_for(surface), spec.default_setup_for(surface)).unwrap();
            let read = |file: &str, blocks: &[&str], key: &str| {
                let file = pack.iter().find(|f| f.name.eq_ignore_ascii_case(file)).unwrap();
                let lsp = rbr_ngp_car::lsp_patch::Lsp::new(String::from_utf8_lossy(&file.bytes).into_owned());
                atof(&lsp.get(blocks, key).unwrap_or_else(|e| panic!("{name} {surface}: {e}"))) as f64
            };
            for (rear, w, wheel) in [(false, 0, "LF"), (true, 2, "LB")] {
                let setup = |block: String, key: &str| read(&format!("setups/d_{surface}.lsp"), &[&block], key);
                let spring = |key: &str| setup(format!("SpringDamper{wheel}"), key);
                let front = car.cg.unwrap()[0] / car.wheelbase.unwrap();
                let load = 9.81 * car.mass.unwrap() * if rear { 1.0 - front } else { front } / 2.0;
                let ratio = ratios[surface][w];
                let along = load * ratio / factors[surface][w];
                let strut =
                    spring("SpringLength") + spring("HelperSpringMinLength") - along / spring("SpringStiffness");
                let stop =
                    |key: &str| read(&format!("{surface}.lsp"), &[&format!("CAR_WHEEL_{wheel}"), "SpringDamper"], key);
                // The pose at init hangs the wheel at this blend of the stops (`derive::rest_travel`).
                let hanging = 0.67 * stop("OuterBumpRubberPos") + 0.33 * stop("InnerBumpRubberPos");
                let height = car.suspension[w].at_init.as_ref().unwrap().hub[2] + ratio * (hanging - strut);
                let ours = rbr_ngp_car::geometry::stance(&car, rear).unwrap().height;
                assert!((ours - height).abs() < 1e-3, "{name} {surface} {wheel}: hub at {ours} m, {height} on NGP");
            }
        }
    }
}

/// The tilt and the tie rod of a wheel in a saved setup move its rest pose as the same change in the pack's own setup
/// file does, that wheel's alone; a saved setup that already carries the pose gives it once.
#[test]
fn an_edited_link_moves_its_wheel_s_rest_pose_as_the_pack_s_file_does() {
    use rbr_ngp_car::player::{with_spec_setup, PLAYER};
    let Some(packs) = pack_folders() else {
        eprintln!("RBR_CAR_PACKS unset: skipped");
        return;
    };
    let surface = "gravel";
    for (name, pack) in packs.iter().step_by(packs.len().div_ceil(8)) {
        let car = import(name, pack).unwrap().car;
        let resolved = |car: &Car, setup: &str| car.resolve(car.variant_for(surface), Some(setup)).unwrap();
        let own = resolved(&car, "default-gravel");
        let mut edited = pack.clone();
        let file = edited.iter_mut().find(|f| f.name.eq_ignore_ascii_case("setups/d_gravel.lsp")).unwrap();
        let mut lsp = rbr_ngp_car::lsp_patch::Lsp::new(String::from_utf8_lossy(&file.bytes).into_owned());
        for (key, by) in [("WheelAxisInclination", 0.01), ("SteeringRodLength", 0.001)] {
            let value = atof(&lsp.get(&["WheelLF"], key).unwrap()) + by;
            lsp.set(&["WheelLF"], key, &value.to_string()).unwrap();
        }
        file.bytes = lsp.text.into_bytes();
        let want = resolved(&import(name, &edited).unwrap().car, "default-gravel");
        let pose = |car: &Car, w: usize| car.suspension[w].at_init.clone().unwrap();
        let edit = |field: &str, v: f64| (format!("suspension.LF.{field}"), serde_json::json!(v));
        let links = [
            edit("axle_inclination", want.suspension[0].axle_inclination.unwrap()),
            edit("tie_rod_length", want.suspension[0].tie_rod_length.unwrap()),
        ];
        let posed = [edit("at_init.camber", pose(&want, 0).camber), edit("at_init.toe", pose(&want, 0).toe)];
        for edits in [links.to_vec(), [links.to_vec(), posed.to_vec()].concat()] {
            let setup = car.setup_over_default(surface, edits.into_iter().collect());
            let got = resolved(&with_spec_setup(&car, surface, &setup).unwrap(), PLAYER);
            let (a, b, was) = (pose(&got, 0), pose(&want, 0), pose(&own, 0));
            assert!((a.camber - b.camber).abs() < 1e-6 && (a.toe - b.toe).abs() < 1e-6, "{name}: {a:?} against {b:?}");
            assert!((a.camber - was.camber).abs() > 0.005, "{name}: the camber stayed at {}", was.camber);
            assert!((a.toe - was.toe).abs() > 0.002, "{name}: the toe stayed at {}", was.toe);
            assert!((1..4).all(|w| pose(&got, w) == pose(&own, w)), "{name}: another wheel moved");
        }
    }
}
