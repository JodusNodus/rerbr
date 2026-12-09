//! The core fields that are views over keys left in the namespace: recomputed on import, ignored on export.

use crate::scan::Entry;
use crate::slots::{file_rank, file_role, Role};
use rbr_car_spec::car::{Car, Source};
use rbr_car_spec::Layout;

/// The scanned files of a pack.
pub struct View<'a> {
    pub names: &'a [&'a str],
    pub texts: &'a [String],
    pub entries: &'a [Vec<Entry>],
}

impl View<'_> {
    /// The numbers of a key under a group in the first file of a role (tarmac before the other surfaces), when it is there
    /// once.
    fn numbers(&self, role: Role, under: &[&str], key: &str) -> Option<Vec<f64>> {
        let mut files: Vec<usize> =
            (0..self.names.len()).filter(|&f| file_role(self.names[f]).map(|r| r.0) == Some(role)).collect();
        files.sort_by_key(|&f| file_rank(self.names[f]));
        files.into_iter().find_map(|f| {
            let found: Vec<&Entry> = self.entries[f].iter().filter(|e| e.key == key && e.under(under)).collect();
            let [e] = found[..] else { return None };
            e.texts(&self.texts[f]).iter().map(|t| t.parse::<f64>().ok()).collect()
        })
    }

    fn number(&self, role: Role, under: &[&str], key: &str) -> Option<f64> {
        self.numbers(role, under, key)?.first().copied()
    }
}

/// NGP's gear list: a ratio is the gear's teeth over the pinion's.
fn ratio(view: &View, id: f64) -> Option<f64> {
    let (pinion, gear) = (
        view.number(Role::Options, &["DriveOptions"], &format!("GearList{:02}Pinion", id as u32))?,
        view.number(Role::Options, &["DriveOptions"], &format!("GearList{:02}Gear", id as u32))?,
    );
    (pinion > 0.0 && gear != 0.0).then_some(gear / pinion)
}

pub fn fill(view: &View, car: &mut Car) {
    let derived = |car: &mut Car, field: &str, rule: &str| {
        car.provenance.insert(field.to_owned(), Source::Derived(rule.to_owned()));
    };
    // The axle joints sit on the wheel centres' lines across the car; the front axle is at negative y.
    let joint = |wheel: &str| {
        view.numbers(Role::Surface, &["Wheel", wheel], "vecDriveAxleJointPos_VF").and_then(|v| v.get(1).copied())
    };
    if let (Some(f), Some(r)) = (joint("CAR_WHEEL_LF"), joint("CAR_WHEEL_LB")) {
        car.wheelbase = Some((f - r).abs());
        derived(car, "wheelbase", "axle joint y of the left front and left rear wheel");
    }
    if let Some(features) = view.number(Role::Options, &["DriveOptions"], "Features_NGP") {
        car.driveline.layout = match features as u32 & 0xF {
            3 | 4 => Some(Layout::Fwd),
            5 => Some(Layout::Rwd),
            1 | 6 | 7 => Some(Layout::Awd),
            _ => None,
        };
        derived(car, "driveline.layout", "drivetrain type, the low nibble of Features_NGP");
    }
    let id = |key: &str| view.number(Role::Setup, &["CarSetup", "Drive"], key);
    // GearId0 is reverse (a negative gear), the next is neutral (no teeth), the rest the forward gears.
    let ids: Vec<f64> = (0..16).map_while(|k| id(&format!("GearId{k}"))).collect();
    let gear = |k: usize| ids.get(k).and_then(|i| ratio(view, *i));
    let forward: Vec<f64> = (1..ids.len()).filter_map(gear).filter(|r| *r > 0.0).collect();
    if !forward.is_empty() {
        car.driveline.gear_ratios = forward;
        car.driveline.reverse_ratio = gear(0).map(f64::abs);
        // The drop gear's row holds the big wheel as the pinion: its reduction is the row's ratio inverted (all 42 packs
        // give 3.5 to 7.5 this way, 0.1 to 0.3 the other).
        let drive = |key: &str| id(key).and_then(|i| ratio(view, i));
        car.driveline.final_drive = match (drive("FinalDriveId"), drive("DropGearId").map(f64::recip)) {
            (Some(a), Some(b)) => Some(a * b),
            (a, b) => a.or(b),
        };
        derived(car, "driveline.gear_ratios", "the default setup's gear ids through the gear list (teeth ratio)");
        derived(car, "driveline.final_drive", "final drive row times the drop gear row inverted, of the default setup");
    }
}
