//! A pack with no donor: each file is written from the installed NGP cars nearest the AC car (same drive layout and
//! gear count, nearest in log mass and log power, up to `NEAREST`). A key a majority of them hold is written; its value
//! is the median of theirs. Geometry keys (positions that only mean something together) come whole from the nearest
//! car. What the AC car defines is then written over it by `convert`.
use crate::car::{AcCar, Drive as AcDrive};
use crate::corpus::{file_names, Peer};
use crate::provenance::Source;
use crate::tree::{Block, Item};
use rbr_formats::car_specs::Drive;
use std::collections::{BTreeMap, HashMap};

/// How many installed cars a value is the median of.
pub const NEAREST: usize = 7;

/// Keys of the wheel blocks that are one geometry: taken from the nearest car, not mixed.
const COHERENT: [&str; 30] = [
    "vecDriveAxleJointPos_VF",
    "DriveAxleMountOffset",
    "vecSteeringAxis_VF",
    "WishboneLength",
    "vecJointMount_VF",
    "vecJointAxis_VF",
    "vecSteeringMount_VF",
    "vecStrutRodMount_SF",
    "vecStrutHubPoint_SF",
    "vecStrutHubAxis_SF",
    "StrutDimX",
    "StrutDimZ",
    "WishboneSign",
    "SteeringSign",
    "vecPosOffset_NGP",
    // The setup's wheel and spring blocks hold the same geometry's lengths and slots.
    "TopMountSlot",
    "SteeringRodLength",
    "StrutPlatformHeight",
    "WheelAxisInclination",
    "SpringLength",
    "HelperSpringLength",
    // The options' top mounts sit on the same geometry (a mix of cars' tops on one car's joints leans the strut).
    "nTopMountPositions",
    "vecTopMount00",
    "vecTopMount01",
    "vecTopMount02",
    "vecTopMount03",
    "vecTopMount04",
    "vecTopMount05",
    "vecTopMount06",
    "vecTopMount07",
];

/// The drivetrain type's keys: the bitfield `Features_NGP` (its median is a type no peer has) and the diffs' maps, ranges
/// and speed tables, which only mean something with their type. Whole from the nearest car, as the geometry is.
fn drivetrain_key(key: &str) -> bool {
    key == "Features_NGP"
        || ["CenterDiff", "CenterSpeedMap", "FrontDiff", "RearDiff", "DiffMapLock"].iter().any(|p| key.starts_with(p))
}

/// What picks the installed cars nearest a car: its drive layout, gear count, mass and peak power.
#[derive(Clone, Copy, Debug)]
pub struct Want {
    pub drive: Drive,
    /// Gear slots: reverse, neutral and the gears.
    pub slots: usize,
    /// kg.
    pub mass: f64,
    /// Peak power at the crank, W.
    pub power: f64,
}

impl Want {
    pub fn from_car(car: &AcCar) -> Want {
        let drive = match car.drive {
            AcDrive::Fwd => Drive::Front,
            AcDrive::Rwd => Drive::Rear,
            AcDrive::Awd => Drive::All,
        };
        Want { drive, slots: car.gears.len() + 2, mass: car.mass, power: power(car) }
    }

    pub fn from_spec(spec: &rbr_car_spec::CarSpec) -> Want {
        use rbr_car_spec::Layout;
        let drive = match spec.driveline.layout {
            Layout::Fwd => Drive::Front,
            Layout::Rwd => Drive::Rear,
            Layout::Awd => Drive::All,
        };
        Want { drive, slots: spec.driveline.gear_ratios.len() + 2, mass: spec.body.mass, power: spec.peak_power() }
    }
}

/// Peak power of the AC car at the crank (W).
fn power(car: &AcCar) -> f64 {
    (0..=(car.limiter as i32 / 100))
        .map(|k| k as f64 * 100.0)
        .map(|rpm| car.wot_torque(rpm) * rpm * std::f64::consts::TAU / 60.0)
        .fold(0.0, f64::max)
}

/// The peers for `car`, nearest first: those with its drive layout and gear count; where none has the count, those of
/// the layout whose count is nearest (the gear rows are laid out for the car afterwards, `gears`), else an error naming
/// the layouts' gear counts.
pub fn nearest<'a>(corpus: &'a [Peer], car: &AcCar, count: usize) -> Result<Vec<&'a Peer>, String> {
    nearest_to(corpus, &Want::from_car(car), count)
}

/// [`nearest`] for what a car wants.
pub fn nearest_to<'a>(corpus: &'a [Peer], want: &Want, count: usize) -> Result<Vec<&'a Peer>, String> {
    let (drive, slots) = (want.drive, want.slots);
    let same_drive: Vec<&Peer> = corpus.iter().filter(|p| p.specs.drive == drive).collect();
    let Some(gap) = same_drive.iter().map(|p| p.gear_slots.abs_diff(slots)).min() else {
        return Err(format!("no installed NGP car with {drive:?} drive"));
    };
    let mut v: Vec<&Peer> = same_drive.into_iter().filter(|p| p.gear_slots.abs_diff(slots) == gap).collect();
    let (lm, lp) = (want.mass.ln(), want.power.max(1.0).ln());
    let dist =
        |p: &Peer| ((p.specs.mass as f64).ln() - lm).powi(2) + ((p.specs.power as f64).max(1.0).ln() - lp).powi(2);
    v.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
    v.truncate(count);
    Ok(v)
}

/// The median of numeric columns, and whether it is one: text and ragged values are the nearest car's.
fn median(values: &[&Vec<String>]) -> (Vec<String>, bool) {
    let n = values[0].len();
    let same_arity = values.iter().all(|v| v.len() == n);
    if !same_arity || n == 0 || values.iter().flat_map(|v| v.iter()).any(|t| t.parse::<f64>().is_err()) {
        return (values[0].clone(), false);
    }
    let column = |i: usize| {
        let mut col: Vec<&String> = values.iter().map(|v| &v[i]).collect();
        col.sort_by(|a, b| a.parse::<f64>().unwrap().total_cmp(&b.parse::<f64>().unwrap()));
        col[col.len() / 2].clone()
    };
    ((0..n).map(column).collect(), true)
}

/// What names an item among its siblings: child or entry, key or ident, and its number among those with the same.
pub type Id = (bool, String, usize);
/// The ids from the file's root down to an item.
pub type Chain = Vec<Id>;
/// Where each entry of a merged file got its value.
pub type Sources = HashMap<Chain, Source>;

/// Each item of a block with what names it among its siblings: kind, key or ident, and its number among those with
/// the same (the four `Wheel` wrappers of a surface file, a key repeated).
pub fn identified(block: &Block) -> Vec<(Id, &Item)> {
    let mut count: std::collections::HashMap<(bool, &str), usize> = Default::default();
    block
        .items
        .iter()
        .map(|item| {
            let (child, name) = match item {
                Item::Entry { key, .. } => (false, key.as_str()),
                Item::Child(c) => (true, c.ident()),
            };
            let n = count.entry((child, name)).or_default();
            *n += 1;
            ((child, name.to_owned(), *n - 1), item)
        })
        .collect()
}

/// The blocks merged: items by first appearance (nearest car first), kept when a majority of the blocks have them.
/// A coherent group (the geometry keys of `COHERENT` inside a wheel's blocks, and `SteeringRackRatio`) is the nearest
/// block's whole: its values, and its absences (a key it lacks is not taken from another car, however many have it).
/// `sources` gets where each entry's value came from, keyed by `chain` plus the entry.
fn merge(blocks: &[&Block], coherent: bool, chain: &mut Chain, sources: &mut Sources) -> Block {
    let mut out = Block { name: blocks[0].name.clone(), via: blocks[0].via.clone(), items: Vec::new() };
    let need = blocks.len().div_ceil(2);
    let ids: Vec<Vec<(Id, &Item)>> = blocks.iter().map(|b| identified(b)).collect();
    let mut seen: Vec<Id> = Vec::new();
    for list in &ids {
        for (id, _) in list {
            if seen.contains(id) {
                continue;
            }
            seen.push(id.clone());
            let found: Vec<&Item> =
                ids.iter().filter_map(|l| l.iter().find(|(i, _)| i == id).map(|(_, it)| *it)).collect();
            // The rack ratio's sign belongs with the steering signs of the geometry it steers (the cars whose rack is
            // ahead of the axle have the opposite sign), so it comes from the same car.
            let whole = !id.0
                && ((coherent && COHERENT.contains(&id.1.as_str()))
                    || id.1 == "SteeringRackRatio"
                    || drivetrain_key(&id.1));
            // Lamp signals are all `1` where a pack has them: any one car's block will do.
            let any = id.0 && id.1 == "LightSystem";
            let owner_has = ids[0].iter().any(|(i, _)| i == id);
            let keep = if whole { owner_has } else { found.len() >= if any { 1 } else { need } };
            if !keep {
                continue;
            }
            chain.push(id.clone());
            if id.0 {
                let kids: Vec<&Block> =
                    found.iter().filter_map(|i| if let Item::Child(c) = i { Some(c) } else { None }).collect();
                // A wheel wrapper holds one `CAR_WHEEL_xx`: its keys are one geometry.
                let geometry =
                    |b: &Block| ["CAR_WHEEL_", "Wheel", "SpringDamper"].iter().any(|p| b.ident().starts_with(p));
                let wheel =
                    geometry(kids[0]) || kids[0].items.iter().any(|i| matches!(i, Item::Child(c) if geometry(c)));
                out.items.push(Item::Child(merge(&kids, coherent || wheel, chain, sources)));
            } else {
                let vals: Vec<&Vec<String>> = found
                    .iter()
                    .filter_map(|i| if let Item::Entry { values, .. } = i { Some(values) } else { None })
                    .collect();
                let (values, source) = if vals.iter().all(|v| *v == vals[0]) {
                    (vals[0].clone(), Source::Common)
                } else if whole {
                    (vals[0].clone(), Source::Nearest)
                } else {
                    let (values, numeric) = median(&vals);
                    (values, if numeric { Source::Median } else { Source::Nearest })
                };
                sources.insert(chain.clone(), source);
                out.items.push(Item::Entry { key: id.1.clone(), values });
            }
            chain.pop();
        }
    }
    out
}

/// The baseline files of a pack and where each key's value came from.
pub struct Baseline {
    pub files: BTreeMap<String, Vec<u8>>,
    pub sources: BTreeMap<String, Sources>,
}

/// The baseline pack for `car`: file name to text, with the source of every entry.
pub fn baseline_with_sources(corpus: &[Peer], car: &AcCar) -> Result<Baseline, String> {
    baseline_to(corpus, &Want::from_car(car))
}

/// [`baseline_with_sources`] for what a car wants.
pub fn baseline_to(corpus: &[Peer], want: &Want) -> Result<Baseline, String> {
    let peers = nearest_to(corpus, want, NEAREST)?;
    let (mut files, mut sources) = (BTreeMap::new(), BTreeMap::new());
    for f in file_names() {
        let blocks: Vec<&Block> = peers.iter().map(|p| &p.files[&f]).collect();
        let mut src = Sources::new();
        let merged = merge(&blocks, false, &mut Vec::new(), &mut src);
        files.insert(f.clone(), merged.text().into_bytes());
        sources.insert(f, src);
    }
    Ok(Baseline { files, sources })
}

/// The baseline pack's files for `car`: file name to text.
pub fn baseline(corpus: &[Peer], car: &AcCar) -> Result<BTreeMap<String, Vec<u8>>, String> {
    Ok(baseline_with_sources(corpus, car)?.files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wheel(top: &str, other: &str) -> Block {
        Block::parse(&format!(
            "((\"Wheel\"\n (\"WheelOptionsLF\"\n  nTopMountPositions 7\n  vecTopMount00 {top}\n  Mass {other}\n )))\n"
        ))
        .unwrap()
    }

    #[test]
    fn top_mounts_come_whole_from_the_nearest_car_with_the_joints() {
        let (a, b, c) = (wheel("0.42 -2.51 0.66", "1"), wheel("0.56 -2.39 0.70", "5"), wheel("0.50 -2.30 0.80", "9"));
        let text = merge(&[&a, &b, &c], false, &mut Vec::new(), &mut Sources::new()).text();
        assert!(text.contains("vecTopMount00") && text.contains("0.42 -2.51 0.66"), "{text}");
        // A key not in the list is still the median of the peers'.
        assert!(text.contains("Mass\t\t5"), "{text}");
    }

    fn options(positions: Option<&str>, mounts: &[(&str, &str)]) -> String {
        let mut t = String::from("((\"Wheel\"\n (\"WheelOptionsLF\"\n");
        if let Some(n) = positions {
            t += &format!("  nTopMountPositions {n}\n");
        }
        for (k, v) in mounts {
            t += &format!("  {k} {v}\n");
        }
        t + " )))\n"
    }

    #[test]
    fn a_coherent_group_is_the_nearest_cars_with_its_absences() {
        // The nearest car has one top mount; the two others have three, a majority holds `vecTopMount01`.
        let a = Block::parse(&options(Some("0"), &[("vecTopMount00", "1 1 1")])).unwrap();
        let three = [("vecTopMount00", "2 2 2"), ("vecTopMount01", "3 3 3"), ("vecTopMount02", "4 4 4")];
        let b = Block::parse(&options(Some("2"), &three)).unwrap();
        let c = Block::parse(&options(Some("2"), &three)).unwrap();
        let mut src = Sources::new();
        let text = merge(&[&a, &b, &c], false, &mut Vec::new(), &mut src).text();
        assert!(text.contains("nTopMountPositions\t\t0") && text.contains("vecTopMount00\t\t1 1 1"), "{text}");
        assert!(!text.contains("vecTopMount01") && !text.contains("vecTopMount02"), "{text}");
        // The nearest car lacking `nTopMountPositions` leaves it out whatever the others hold.
        let a = Block::parse(&options(None, &[("vecTopMount00", "1 1 1")])).unwrap();
        let text = merge(&[&a, &b, &c], false, &mut Vec::new(), &mut Sources::new()).text();
        assert!(!text.contains("nTopMountPositions"), "{text}");
        // A key outside the group is still the others' median.
        let sources: Vec<Source> = src.values().copied().collect();
        assert!(sources.contains(&Source::Nearest), "{sources:?}");
    }

    #[test]
    fn sources_tell_common_median_and_nearest() {
        let blk = |m: &str, same: &str| {
            Block::parse(&format!(
                "((\"Wheel\"\n (\"CAR_WHEEL_LF\"\n  Mass {m}\n  Same {same}\n  Kind \"x{m}\"\n )))\n"
            ))
            .unwrap()
        };
        let (a, b, c) = (blk("1", "7"), blk("5", "7"), blk("9", "7"));
        let mut src = Sources::new();
        merge(&[&a, &b, &c], false, &mut Vec::new(), &mut src);
        let by_key = |k: &str| src.iter().find(|(c, _)| c.last().is_some_and(|i| i.1 == k)).map(|(_, s)| *s).unwrap();
        assert_eq!(by_key("Mass"), Source::Median);
        assert_eq!(by_key("Same"), Source::Common);
        assert_eq!(by_key("Kind"), Source::Nearest);
    }

    #[test]
    fn the_drivetrain_type_comes_whole_from_the_nearest_car() {
        let blk = |f: &str, c: &str| {
            Block::parse(&format!(
                "((\"X\"\n DriveOptions\n (\"o\"\n  Features_NGP {f}\n  CenterDiffTorqueMax {c}\n  Other {f}\n )))\n"
            ))
            .unwrap()
        };
        let (a, b, c) = (blk("100", "1"), blk("300", "0"), blk("500", "0"));
        let text = merge(&[&a, &b, &c], false, &mut Vec::new(), &mut Sources::new()).text();
        // The median of the three types would be 300; the diff's range goes with the nearest's type.
        assert!(text.contains("Features_NGP\t\t100") && text.contains("CenterDiffTorqueMax\t\t1"), "{text}");
        assert!(text.contains("Other\t\t300"), "{text}");
    }
}
