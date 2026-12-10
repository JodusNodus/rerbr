//! `dependence CAR_DIR [--exclude NAME...] [--out DIR]`: the car's core filled from the installed packs three
//! ways, to see what the reference pack decides: the full corpus, the full corpus minus the seven packs nearest
//! the car (and the `--exclude`d ones), and every third pack. Prints, per run, the reference chosen and how many
//! key lines of the exported pack differ from the full-corpus pack. The core itself is identical in the three by
//! construction (it is filled, not made); what differs is each reference pack's NGP-only values. With `--out DIR`
//! the three packs are kept there (`full`, `minus-its-seven-nearest`, `every-third`).
use rbr_ac_cars::source::Prefer;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let car_dir = PathBuf::from(args.first().ok_or("dependence needs CAR_DIR")?);
    let core = rbr_ac_cars::spec::from_car_dir(&car_dir, Prefer::Archive)?.car;
    let rsf = std::env::var_os("RBR_RSF").map(PathBuf::from);
    let (mut full, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(rsf.as_deref()));
    for w in args.windows(2).filter(|w| w[0] == "--exclude") {
        full.retain(|p| !p.name.to_lowercase().contains(&w[1].to_lowercase()));
    }
    let want = rbr_ngp_car::fill::Want::from_core(&core)?;
    let seven: Vec<String> =
        rbr_ngp_car::fill::nearest_to(&full, &want, 7)?.iter().map(|p| p.name.clone()).collect();
    let minus: Vec<rbr_ngp_car::fill::Peer> =
        full.iter().filter(|p| !seven.contains(&p.name)).cloned().collect();
    let every_third: Vec<rbr_ngp_car::fill::Peer> =
        full.iter().enumerate().filter(|(i, _)| i % 3 == 0).map(|(_, p)| p.clone()).collect();
    let out = args.windows(2).find(|w| w[0] == "--out").map(|w| PathBuf::from(&w[1]));
    let run = |tag: &str, peers: &[rbr_ngp_car::fill::Peer]| -> Result<Vec<rbr_ngp_car::PackFile>, String> {
        let mut car = core.clone();
        let report = rbr_ngp_car::fill::fill_ngp(&mut car, peers)?;
        let files = rbr_ngp_car::export(&car)?;
        println!("{tag}: reference {}", report.reference);
        if let Some(dir) = &out {
            rbr_ngp_car::write_dir(&files, &dir.join(tag))?;
        }
        Ok(files)
    };
    let full_files = run("full", &full)?;
    for (tag, peers) in [("minus-its-seven-nearest", &minus), ("every-third", &every_third)] {
        let files = run(tag, peers)?;
        let changed = changed_keys(&full_files, &files);
        println!(
            "{tag}: {} key lines differ from full ({})",
            changed.len(),
            changed.iter().take(12).cloned().collect::<Vec<_>>().join(", ")
        );
    }
    Ok(())
}

fn changed_keys(a: &[rbr_ngp_car::PackFile], b: &[rbr_ngp_car::PackFile]) -> BTreeSet<String> {
    let mut changed = BTreeSet::new();
    for (x, y) in a.iter().zip(b) {
        let (tx, ty) = (String::from_utf8_lossy(&x.bytes), String::from_utf8_lossy(&y.bytes));
        for (l, m) in tx.lines().zip(ty.lines()).filter(|(l, m)| l != m) {
            changed.insert(l.split_whitespace().next().or(m.split_whitespace().next()).unwrap_or("").to_owned());
        }
    }
    changed
}
