//! `dependence SPEC.json [--exclude NAME...] [--out DIR]`: the spec onto the installed packs three ways, to see what the packs the
//! reference comes from decide: the full corpus, the full corpus minus the seven packs nearest the spec (and the
//! `--exclude`d ones), and every third pack. Prints, per run, the reference chosen, and over the keys the three packs
//! share: how many differ by label (`spec`, `derived`, `ngp-constant` in the first run), and lists every `spec` or
//! `derived` key whose value is not identical in the three. With `--out DIR` the three packs are kept there (`full`,
//! `minus-its-seven-nearest`, `every-third`).
use rbr_ngp_car::provenance::{Provenance, Source};
use rbr_ngp_car::fill::{nearest_to, Want};
use std::collections::BTreeMap;
use std::path::PathBuf;

type Key = (String, String, usize);

fn index(p: &[Provenance]) -> BTreeMap<Key, &Provenance> {
    let mut seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    p.iter()
        .map(|e| {
            let n = seen.entry((e.file.clone(), e.path.clone())).or_default();
            *n += 1;
            ((e.file.clone(), e.path.clone(), *n - 1), e)
        })
        .collect()
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let spec = rbr_car_spec::CarSpec::read(&PathBuf::from(args.first().ok_or("dependence needs SPEC.json")?))?;
    let rsf = std::env::var_os("RBR_RSF").map(PathBuf::from);
    let (mut full, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(rsf.as_deref()));
    for w in args.windows(2).filter(|w| w[0] == "--exclude") {
        full.retain(|p| !p.name.to_lowercase().contains(&w[1].to_lowercase()));
    }
    let want = Want::from_spec(&spec);
    let chosen: Vec<String> = nearest_to(&full, &want, 7)?.iter().map(|p| p.name.clone()).collect();
    println!("the seven nearest: {}", chosen.join(", "));
    let take = |keep: &dyn Fn(usize, &str) -> bool| -> Vec<_> {
        let (peers, _) = rbr_ngp_car::fill::load_peers(&rbr_ngp_car::fill::default_dirs(rsf.as_deref()));
        peers
            .into_iter()
            .filter(|p| {
                !args.windows(2).any(|w| w[0] == "--exclude" && p.name.to_lowercase().contains(&w[1].to_lowercase()))
            })
            .enumerate()
            .filter(|(i, p)| keep(*i, &p.name))
            .map(|(_, p)| p)
            .collect()
    };
    let corpora = [
        ("full", take(&|_, _| true)),
        ("minus its seven nearest", take(&|_, n| !chosen.iter().any(|c| c == n))),
        ("every third", take(&|i, _| i % 3 == 0)),
    ];
    let keep = args.windows(2).find(|w| w[0] == "--out").map(|w| PathBuf::from(&w[1]));
    let out =
        keep.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("rbr-dependence-{}", std::process::id())));
    let mut runs = Vec::new();
    for (name, peers) in &corpora {
        let dir = out.join(name.replace(' ', "-"));
        let report = rbr_ac_cars::convert::convert_spec(&spec, peers, &dir)?;
        let reference = report.notes.iter().find(|n| n.starts_with("reference pack")).cloned().unwrap_or_default();
        println!("{name}: {} packs, {reference}", peers.len());
        runs.push(report.provenance);
    }
    let idx: Vec<_> = runs.iter().map(|r| index(r)).collect();
    let (mut shared, mut missing, mut differing) = (0usize, 0usize, 0usize);
    let mut by_label: BTreeMap<&str, [usize; 2]> = BTreeMap::new();
    let mut bad: Vec<String> = Vec::new();
    for (key, a) in &idx[0] {
        let (Some(b), Some(c)) = (idx[1].get(key), idx[2].get(key)) else {
            missing += 1;
            continue;
        };
        shared += 1;
        let same = a.value == b.value && a.value == c.value;
        let label = a.source.name();
        by_label.entry(label).or_default()[usize::from(!same)] += 1;
        if !same {
            differing += 1;
            if matches!(a.source, Source::Spec | Source::Derived) || matches!(b.source, Source::Spec | Source::Derived)
            {
                bad.push(format!("{}\t{}\t{} | {} | {}", key.0, key.1, a.value, b.value, c.value));
            }
        }
    }
    println!("keys in all three: {shared} ({missing} of the first run's are not in the other two: structure follows the reference)");
    for (label, [same, diff]) in &by_label {
        println!("  {label:13} identical {same:5}  differing {diff:5}");
    }
    println!("{differing} keys differ; spec/derived keys that differ ({}):", bad.len());
    bad.iter().for_each(|l| println!("  {l}"));
    if keep.is_none() {
        let _ = std::fs::remove_dir_all(out);
    }
    Ok(())
}
