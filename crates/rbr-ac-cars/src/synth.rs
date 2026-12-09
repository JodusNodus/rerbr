//! A pack with no donor: each file is written from the installed NGP cars nearest the AC car (same drive layout and
//! gear count, nearest in log mass and log power, up to `NEAREST`). A key a majority of them hold is written; its value
//! is the median of theirs. Geometry keys (positions that only mean something together) come whole from the nearest
//! car. What the AC car defines is then written over it by `convert`.
use crate::car::{AcCar, Drive as AcDrive};
use crate::corpus::{file_names, Peer};
use crate::tree::{Block, Item};
use rbr_formats::car_specs::Drive;
use std::collections::BTreeMap;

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

fn drive_of(car: &AcCar) -> Drive {
    match car.drive {
        AcDrive::Fwd => Drive::Front,
        AcDrive::Rwd => Drive::Rear,
        AcDrive::Awd => Drive::All,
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
    let (drive, slots) = (drive_of(car), car.gears.len() + 2);
    let same_drive: Vec<&Peer> = corpus.iter().filter(|p| p.specs.drive == drive).collect();
    let Some(gap) = same_drive.iter().map(|p| p.gear_slots.abs_diff(slots)).min() else {
        return Err(format!("no installed NGP car with {:?} drive", car.drive));
    };
    let mut v: Vec<&Peer> = same_drive.into_iter().filter(|p| p.gear_slots.abs_diff(slots) == gap).collect();
    let (lm, lp) = (car.mass.ln(), power(car).max(1.0).ln());
    let dist =
        |p: &Peer| ((p.specs.mass as f64).ln() - lm).powi(2) + ((p.specs.power as f64).max(1.0).ln() - lp).powi(2);
    v.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
    v.truncate(count);
    Ok(v)
}

fn median(values: Vec<&Vec<String>>) -> Vec<String> {
    let n = values[0].len();
    let same_arity = values.iter().all(|v| v.len() == n);
    if !same_arity || n == 0 || values.iter().flat_map(|v| v.iter()).any(|t| t.parse::<f64>().is_err()) {
        // Text or ragged: the nearest car's.
        return values[0].clone();
    }
    (0..n)
        .map(|i| {
            let mut col: Vec<&String> = values.iter().map(|v| &v[i]).collect();
            col.sort_by(|a, b| a.parse::<f64>().unwrap().total_cmp(&b.parse::<f64>().unwrap()));
            col[col.len() / 2].clone()
        })
        .collect()
}

type Id = (bool, String, usize);

/// Each item of a block with what names it among its siblings: kind, key or ident, and its number among those with
/// the same (the four `Wheel` wrappers of a surface file, a key repeated).
fn identified(block: &Block) -> Vec<(Id, &Item)> {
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
fn merge(blocks: &[&Block], coherent: bool) -> Block {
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
            // Lamp signals are all `1` where a pack has them: any one car's block will do.
            let any = id.0 && id.1 == "LightSystem";
            if found.len() < if any { 1 } else { need } {
                continue;
            }
            if id.0 {
                let kids: Vec<&Block> =
                    found.iter().filter_map(|i| if let Item::Child(c) = i { Some(c) } else { None }).collect();
                // A wheel wrapper holds one `CAR_WHEEL_xx`: its keys are one geometry.
                let geometry =
                    |b: &Block| ["CAR_WHEEL_", "Wheel", "SpringDamper"].iter().any(|p| b.ident().starts_with(p));
                let wheel =
                    geometry(kids[0]) || kids[0].items.iter().any(|i| matches!(i, Item::Child(c) if geometry(c)));
                out.items.push(Item::Child(merge(&kids, coherent || wheel)));
            } else {
                let vals: Vec<&Vec<String>> = found
                    .iter()
                    .filter_map(|i| if let Item::Entry { values, .. } = i { Some(values) } else { None })
                    .collect();
                // The rack ratio's sign belongs with the steering signs of the geometry it steers (the cars whose rack is
                // ahead of the axle have the opposite sign), so it comes from the same car.
                let whole = (coherent && COHERENT.contains(&id.1.as_str())) || id.1 == "SteeringRackRatio";
                let values = if whole { vals[0].clone() } else { median(vals) };
                out.items.push(Item::Entry { key: id.1.clone(), values });
            }
        }
    }
    out
}

/// The baseline pack's files for `car`: file name to text.
pub fn baseline(corpus: &[Peer], car: &AcCar) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let peers = nearest(corpus, car, NEAREST)?;
    file_names()
        .into_iter()
        .map(|f| {
            let blocks: Vec<&Block> = peers.iter().map(|p| &p.files[&f]).collect();
            Ok((f, merge(&blocks, false).text().into_bytes()))
        })
        .collect()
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
        let text = merge(&[&a, &b, &c], false).text();
        assert!(text.contains("vecTopMount00") && text.contains("0.42 -2.51 0.66"), "{text}");
        // A key not in the list is still the median of the peers'.
        assert!(text.contains("Mass\t\t5"), "{text}");
    }
}
