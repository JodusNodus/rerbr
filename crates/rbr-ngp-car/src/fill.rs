//! Filling a car that has no `ngp` namespace from the installed NGP packs: [`fill_ngp`] takes the pack of the
//! installed car nearest the core (drive layout, gear count, log mass and log power), writes the core's values and
//! the encodings the slot table does not own into its text (gear rows and slots, shift tables, the options' torque
//! rows, the centre diff's map and a type 7 split, a downforce key the reference lacks, `CarId`, the disc, tyre and
//! spring keys, the strut fit's keys, the centre of gravity's forward component), imports the result through the
//! slot table ([`crate::slots`]) and overlays the source core where the import could not claim a value. Peers are
//! read from the folders given ([`load_peers`]) and never written to; a caller converting many cars loads them
//! once. The suspension fit ([`crate::geometry`]) sits here: its outputs are NGP strut keys, fitted from the
//! core's hardpoints.

use crate::gears;
use crate::geometry::{
    axle_geometry, from_pack, pose, rest_height, spring_free_length, steering_gain, Params, WheelGeometry, V3,
};
use crate::lsp_patch::Lsp;
use crate::slots;
use crate::tree::Block;
use rbr_car_spec::car::{Car, Source};
use rbr_car_spec::Layout;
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

#[derive(Clone)]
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
pub fn load_peers(dirs: &[PathBuf]) -> (Vec<Peer>, Vec<String>) {
    let (mut peers, mut skipped) = (Vec::new(), Vec::new());
    for dir in dirs {
        // A folder holding packs, or one pack itself (a donor folder, or a zip file).
        let mut entries: Vec<PathBuf> = Vec::new();
        if dir.is_file() || dir.join("common.lsp").is_file() {
            entries.push(dir.clone());
        } else if let Ok(rd) = std::fs::read_dir(dir) {
            entries.extend(rd.flatten().map(|e| e.path()));
        } else {
            continue;
        }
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
    pub fn from_core(car: &Car) -> Result<Want, String> {
        let layout = car.driveline.layout.ok_or("no drive layout in the core")?;
        let drive = match layout {
            Layout::Fwd => Drive::Front,
            Layout::Rwd => Drive::Rear,
            Layout::Awd => Drive::All,
        };
        let mass = car.mass.ok_or("no mass in the core")?;
        Ok(Want { drive, slots: car.driveline.gear_ratios.len() + 2, mass, power: peak_power(car) })
    }
}

/// The nearest peers for what a car wants.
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

const WHEELS: [(&str, &str, &str, bool); 4] = [
    ("CAR_WHEEL_LF", "WheelLF", "SpringDamperLF", true),
    ("CAR_WHEEL_RF", "WheelRF", "SpringDamperRF", true),
    ("CAR_WHEEL_LB", "WheelLB", "SpringDamperLB", false),
    ("CAR_WHEEL_RB", "WheelRB", "SpringDamperRB", false),
];
/// NGP's torque table has 16 knots.
const KNOTS: usize = 16;
/// NGP's reference speed for the downforce keys: 150 km/h, m/s.
const NGP_DOWNFORCE_SPEED: f64 = 41.666668;
/// NGP's `EngineMass_NGP` is the engine's thermal mass: 20.0 kg per litre of displacement in all 42 installed packs
/// (19.5 to 20.5), against the physical engine mass (`derive::ENGINE_KG_PER_LITRE` per litre).
const ENGINE_THERMAL_SHARE: f64 = 20.0 / rbr_car_spec::derive::ENGINE_KG_PER_LITRE;
/// NGP's `BrakeRadiusEff` is where the pad's force acts: the middle of the friction ring, `(1 + ring) / 2` of the outer
/// radius (the installed packs' median is 0.63 of the rim's radius; 0.81 of a disc at 0.75 of the rim gives 0.61).
const EFFECTIVE_RADIUS: f64 = (1.0 + rbr_car_spec::derive::DISC_RING) / 2.0;
/// `BrakePlateArea_NGP` over the area of the friction ring's two faces: 0.857 median over the 84 front and rear discs of the
/// installed packs (0.66 to 1.13).
const PLATE_FILL: f64 = 0.857;
/// `BrakeVentArea_NGP` over `BrakePlateArea_NGP`: 1.05 in 61 of the 73 installed discs that have one (up to 1.18).
const VENT_TO_PLATE: f64 = 1.05;

/// A disc's `(BrakeRadiusEff, BrakePlateArea)` for its outer radius.
fn brake_disc_keys(outer_radius: f64) -> (f64, f64) {
    let ring = rbr_car_spec::derive::DISC_RING;
    (
        EFFECTIVE_RADIUS * outer_radius,
        PLATE_FILL * 2.0 * std::f64::consts::PI * outer_radius.powi(2) * (1.0 - ring * ring),
    )
}

fn n(x: f64) -> String {
    let s = format!("{x:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// NGP's inverse inertia diagonal in its axes (`x` lateral, `y` forward, `z` up: pitch, roll, yaw) of the core's
/// `[roll, pitch, yaw]` moments.
pub fn inverse_inertia([roll, pitch, yaw]: [f64; 3]) -> [f64; 3] {
    [1.0 / pitch, 1.0 / roll, 1.0 / yaw]
}

/// The 16 `(rpm, shape)` knots of NGP's torque table and the peak torque the shape is relative to: 14 knots from 0 to
/// the limiter, then the cut (0) just above it and far above it.
pub fn torque_table(car: &Car) -> Result<([f64; KNOTS], [f64; KNOTS], f64), String> {
    let curve = car.engine.torque.as_ref().ok_or("no torque curve in the core")?;
    let limit = car.engine.rev_limit_rpm.ok_or("no rev limit in the core")?;
    let peak = curve.peak().map(|(y, _)| y).filter(|y| *y > 0.0).ok_or("the torque curve peaks at 0")?;
    let mut rpm = [0.0; KNOTS];
    let mut shape = [0.0; KNOTS];
    for i in 0..14 {
        rpm[i] = (limit * i as f64 / 13.0).round();
        shape[i] = curve.at(rpm[i]) / peak;
    }
    rpm[14] = limit + 250.0;
    rpm[15] = limit + 2375.0;
    Ok((rpm, shape, peak))
}

/// The tooth counts `(pinion, gear)` whose ratio `gear / pinion` is nearest `ratio` (pinions 10 to 30).
pub fn teeth(ratio: f64) -> (u32, i32) {
    let r = ratio.abs();
    let (p, g) = (10..=30u32)
        .map(|p| (p, (r * p as f64).round() as i32))
        .min_by(|a, b| {
            let e = |&(p, g): &(u32, i32)| (g as f64 / p as f64 - r).abs();
            e(a).total_cmp(&e(b))
        })
        .unwrap();
    (p, if ratio < 0.0 { -g } else { g })
}

/// What a fill did.
#[derive(Debug, Default)]
pub struct FillReport {
    /// The reference pack chosen.
    pub reference: String,
    /// `(file, what, old, new)` for every value written.
    pub changes: Vec<(String, String, String, String)>,
    pub notes: Vec<String>,
    /// `[front, rear]`: the axle's suspension geometry is the core's hardpoints fitted to a strut (`geometry`),
    /// not the reference's kept linkage.
    pub fitted: [bool; 2],
    /// Per wheel `[LF, RF, LR, RR]`: a kept axle whose inclination was solved for the core's static camber.
    pub camber_solved: [bool; 4],
}

struct PackEdit {
    files: BTreeMap<String, Vec<u8>>,
    report: FillReport,
}

impl PackEdit {
    fn lsp(&self, file: &str) -> Result<Lsp, String> {
        let b = self.files.get(file).ok_or_else(|| format!("the reference pack has no {file}"))?;
        Ok(Lsp::new(String::from_utf8_lossy(b).into_owned()))
    }

    /// Reads `file`, applies `edit`, stores it back.
    fn edit(&mut self, file: &str, edit: impl FnOnce(&mut Edit) -> Result<(), String>) -> Result<(), String> {
        let mut e = Edit::new(self.lsp(file)?, file);
        edit(&mut e).map_err(|m| format!("{file}: {m}"))?;
        self.files.insert(file.to_owned(), e.lsp.text.into_bytes());
        self.report.changes.extend(e.changes);
        Ok(())
    }
}

struct Edit {
    lsp: Lsp,
    file: String,
    changes: Vec<(String, String, String, String)>,
}

impl Edit {
    fn new(lsp: Lsp, file: &str) -> Edit {
        Edit { lsp, file: file.to_owned(), changes: Vec::new() }
    }

    fn set(&mut self, path: &[&str], key: &str, value: &str) -> Result<(), String> {
        let old = self.lsp.get(path, key)?;
        let same = |a: &str, b: &str| {
            let (a, b): (Vec<&str>, Vec<&str>) = (a.split_whitespace().collect(), b.split_whitespace().collect());
            a.len() == b.len()
                && a.iter().zip(&b).all(|(x, y)| {
                    x == y || x.parse::<f64>().ok().zip(y.parse::<f64>().ok()).is_some_and(|(x, y)| x == y)
                })
        };
        if !same(&old, value) {
            self.changes.push((self.file.clone(), format!("{}/{key}", path.join("/")), old, value.to_owned()));
        }
        self.lsp.set(path, key, value)
    }

    /// `set` of a value computed with a value of the reference pack in it: kept as a name for those writes (the
    /// provenance of a filled car is per core field, in [`mark`], not per key).
    fn set_ref(&mut self, path: &[&str], key: &str, value: &str) -> Result<(), String> {
        self.set(path, key, value)
    }

    fn num_ref(&mut self, path: &[&str], key: &str, value: f64) -> Result<(), String> {
        self.set(path, key, &n(value))
    }

    /// `set`, or the key added after `after` when the file has none (the optional keys NGP reads when present).
    fn set_or_add(&mut self, path: &[&str], key: &str, value: &str, after: &str) -> Result<(), String> {
        if self.lsp.get(path, key).is_ok() {
            return self.set(path, key, value);
        }
        self.changes.push((self.file.clone(), format!("{}/{key}", path.join("/")), "(none)".into(), value.to_owned()));
        self.lsp.insert_after(path, after, key, value)
    }

    fn num(&mut self, path: &[&str], key: &str, value: f64) -> Result<(), String> {
        self.set(path, key, &n(value))
    }

    fn get_f64(&self, path: &[&str], key: &str) -> Result<f64, String> {
        let v = self.lsp.get(path, key)?;
        v.split_whitespace().next().and_then(|t| t.parse().ok()).ok_or_else(|| format!("{key} {v:?} is not a number"))
    }

    fn vec3(&self, path: &[&str], key: &str) -> Result<[f64; 3], String> {
        let v: Vec<f64> = self.lsp.get(path, key)?.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        <[f64; 3]>::try_from(v).map_err(|_| format!("{key} is not three numbers"))
    }

    /// `set` where the file has the key (keys only some packs have); no change otherwise.
    fn set_if(&mut self, path: &[&str], key: &str, value: f64) -> Result<(), String> {
        if self.lsp.get(path, key).is_ok() {
            self.num(path, key, value)?;
        }
        Ok(())
    }

    /// Widens an option range (`<prefix>Min`, `<prefix>Max`, where the file has it) to hold `value`.
    fn widen(&mut self, path: &[&str], prefix: &str, suffix: &str, value: f64) -> Result<(), String> {
        let (min, max) = (format!("{prefix}Min{suffix}"), format!("{prefix}Max{suffix}"));
        if let (Ok(lo), Ok(hi)) = (self.get_f64(path, &min), self.get_f64(path, &max)) {
            if value < lo {
                self.num_ref(path, &min, value)?;
            }
            if value > hi {
                self.num_ref(path, &max, value)?;
            }
        }
        Ok(())
    }

    /// Moves a vector's x and y by `[dx, dy]` (a vector of the reference's, moved).
    fn shift(&mut self, path: &[&str], key: &str, [dx, dy]: [f64; 2]) -> Result<(), String> {
        let [x, y, z] = self.vec3(path, key)?;
        self.set_ref(path, key, &format!("{} {} {}", n(x + dx), n(y + dy), n(z)))
    }
}

fn v3(a: V3) -> String {
    a.map(n).join(" ")
}

fn nibble(features: f64) -> u32 {
    features as u32 & 0xF
}

/// The common file's `NumberOfGears` and the shift tables for `gears` gears (`gears::shift_rows` on the reference's),
/// scaled by `scale` (the new limiter over the reference's). Rows 8 and 9 are keys NGP reads when present: added, as a
/// pair, after the row before. A zero row the reference has stays as it is.
fn write_shift_tables(e: &mut Edit, gears: usize, scale: f64) -> Result<(), String> {
    e.num(&["CAR_ROOT", "Drive"], "NumberOfGears", (gears + 2) as f64)?;
    let unit = ["CAR_ROOT", "ControlUnit"];
    let table = |e: &Edit, what: &str| -> Vec<f64> {
        (0..gears::SHIFT_ROWS).map(|g| e.get_f64(&unit, &format!("Gear{g}{what}")).unwrap_or(0.0)).collect()
    };
    let (old_up, old_down) = (table(e, "Upshift"), table(e, "Downshift"));
    let (up, down) = gears::shift_rows(&old_up, &old_down, gears);
    for g in 0..gears::SHIFT_ROWS {
        let (u, d) = ((up[g] * scale).round(), (down[g] * scale).round());
        if g >= 8 && u == 0.0 && d == 0.0 {
            continue;
        }
        let after = format!("Gear{}Downshift", g.saturating_sub(1));
        // The shift points are the reference's, scaled to the new limiter: NGP-only, not the core's.
        if g >= 8 || u != 0.0 || old_up[g] != 0.0 {
            e.set_or_add(&unit, &format!("Gear{g}Upshift"), &n(u), &after)?;
        }
        if g >= 8 || d != 0.0 || old_down[g] != 0.0 {
            // After the row's upshift, which a reference whose peers have no upshift there (a top gear) lacks.
            let upshift = format!("Gear{g}Upshift");
            let after = if e.lsp.get(&unit, &upshift).is_ok() { upshift } else { after };
            e.set_or_add(&unit, &format!("Gear{g}Downshift"), &n(d), &after)?;
        }
    }
    Ok(())
}

/// `r_<surface>.lsp`: the gear rows (`ratios`: reverse, then the gears), the final drive and the drop gear in the slots of `layout`.
/// Reverse is a negative row in NGP (the packs' `GearList01Gear -32`): the car drives backwards by it, so it is written
/// negative whichever sign `ratios[0]` has (the core holds its magnitude).
fn write_gear_rows(e: &mut Edit, ratios: &[f64], final_drive: f64, layout: &gears::Layout) -> Result<(), String> {
    e.num(&["DriveOptions"], "Gears", layout.rows as f64)?;
    for (i, ratio) in ratios.iter().copied().enumerate() {
        // Slot 1 reverse, slot 2 neutral, slots 3.. the gears.
        let slot = if i == 0 { 1 } else { i + 2 };
        let (p, g) = teeth(if i == 0 { -ratio.abs() } else { ratio });
        e.set(&["DriveOptions"], &format!("GearList{slot:02}Pinion"), &p.to_string())?;
        e.set(&["DriveOptions"], &format!("GearList{slot:02}Gear"), &g.to_string())?;
    }
    // The final drive is two rows in series: the final drive's (gear / pinion; 1:1 in some packs, a real ratio in
    // others) and the drop gear's (pinion / gear, the donor's 53/12 is 4.4), the slots the setup names. The final
    // drive's row stays, the drop gear makes up the rest; when the gears push both up (`layout.moved`) the final
    // drive is 1:1 and the drop gear carries all of it.
    let (fs, ds) = (layout.final_id, layout.drop_id);
    let row = |e: &mut Edit, slot: u32, key: &str| e.get_f64(&["DriveOptions"], &format!("GearList{slot:02}{key}"));
    if layout.moved {
        for (key, v) in [("Pinion", 25), ("Gear", 25)] {
            e.set(&["DriveOptions"], &format!("GearList{fs:02}{key}"), &v.to_string())?;
        }
        for (what, id) in [("FinalDrive", fs), ("DropGear", ds)] {
            e.num(&["DriveOptions"], &format!("{what}OptionsMin"), id as f64)?;
            e.num(&["DriveOptions"], &format!("{what}OptionsMax"), id as f64)?;
        }
    }
    let (pf, gf) = (row(e, fs, "Pinion")?, row(e, fs, "Gear")?);
    if pf <= 0.0 || gf <= 0.0 {
        return Err(format!("the final drive's slot {fs} is empty"));
    }
    let (p, g) = teeth(final_drive / (gf / pf));
    // The drop gear makes up what the reference's final-drive row leaves of the car's ratio: it depends on that row.
    e.set_ref(&["DriveOptions"], &format!("GearList{ds:02}Pinion"), &g.to_string())?;
    e.set_ref(&["DriveOptions"], &format!("GearList{ds:02}Gear"), &p.to_string())?;
    Ok(())
}

/// `common.lsp` `CAR_ROOT`: the downforce keys, added where the reference pack lacks one. A pack that omits
/// `FrontDownforce_NGP` (several do, meaning 0) used to lose the car's front downforce at `set_if`: the E30's
/// 169 N of 358 N, about half its downforce. The keys are ordinary car-root tweaks the loader reads when present,
/// so a missing one is added after its fellow or after `DragCoefficient`/`FrontArea`.
fn write_downforce(e: &mut Edit, front: f64, rear: f64) -> Result<(), String> {
    let set = |e: &mut Edit, key: &str, value: f64, anchors: &[&str]| -> Result<(), String> {
        if e.lsp.get(&["CAR_ROOT"], key).is_ok() {
            return e.num(&["CAR_ROOT"], key, value.round());
        }
        for after in anchors {
            if e.lsp.get(&["CAR_ROOT"], after).is_ok() {
                return e.set_or_add(&["CAR_ROOT"], key, &n(value.round()), after);
            }
        }
        Err(format!("no anchor for {key} in CAR_ROOT"))
    };
    set(e, "FrontDownforce_NGP", front, &["RearDownforce_NGP", "DragCoefficient", "FrontArea"])?;
    set(e, "RearDownforce_NGP", rear, &["FrontDownforce_NGP", "DragCoefficient", "FrontArea"])
}

/// `r_<surface>.lsp` `DriveOptions`: an AWD car's fixed front/rear torque split as NGP's drivetrain type 7.
/// A source that splits the engine torque by a fixed front share (AC's `FRONT_SHARE`, whatever the centre diff's
/// lock) has no counterpart on types 1 to 6 (the split factor is a fixed 50:50), and on type 7 the drive term
/// splits by `TorqueSplit_NGP` percent to the rear axle (`car_init::drive`, types 6 and 7 otherwise take the same
/// init branches). So: the low nibble of `Features_NGP` becomes 7 (the diff-type nibbles above it stay the
/// reference's) and `TorqueSplit_NGP` is `100 x rear_torque_split`, an integer percent as the key is read.
/// `None` (a two-wheel-drive car, or an AWD car whose source states no fixed share) leaves the reference's
/// drivetrain type and split untouched.
fn write_torque_split(e: &mut Edit, rear_split: Option<f64>) -> Result<(), String> {
    let Some(s) = rear_split else { return Ok(()) };
    let features = e.get_f64(&["DriveOptions"], "Features_NGP")? as u32;
    // The reference word with its type nibble replaced: it depends on the reference.
    e.num_ref(&["DriveOptions"], "Features_NGP", ((features & !0xF) | 7) as f64)?;
    let rear_pct = (s.clamp(0.0, 1.0) * 100.0).round();
    e.set_or_add(&["DriveOptions"], "TorqueSplit_NGP", &n(rear_pct), "Features_NGP")
}

/// `setups/d_<surface>.lsp`: the row each setup gear takes, the final drive's and the drop gear's.
fn write_gear_ids(e: &mut Edit, layout: &gears::Layout) -> Result<(), String> {
    let drive = ["Drive"];
    for (k, id) in layout.ids.iter().enumerate() {
        let after = format!("GearId{}", k.saturating_sub(1));
        e.set_or_add(&drive, &format!("GearId{k}"), &id.to_string(), &after)?;
    }
    // Behind the gears the slots follow from the count; otherwise they are the reference's.
    for (key, id) in [("FinalDriveId", layout.final_id), ("DropGearId", layout.drop_id)] {
        if layout.moved {
            e.num(&drive, key, id as f64)?;
        } else {
            e.num_ref(&drive, key, id as f64)?;
        }
    }
    Ok(())
}

/// FNV-1a of the folder name: the pack's `CarId` (the original anti-tamper check against it is not ported).
fn car_id(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) & 0x7fff_ffff
}

/// The pedal pressure (Pa) at which a brake makes `torque` N·m: NGP's brake torque is `mu x pressure x piston area x
/// effective radius` (`engine_driveline::brake::brake_step`), `mu` the pad's friction at its working temperature
/// (`MidBrakeTempCOF_NGP`), the area and radius those of the front (LF) or rear (LB) wheel in `<surface>.lsp`, else
/// `common.lsp`.
fn brake_pressure(pack: &PackEdit, surface: &str, front: bool, torque: f64) -> Result<f64, String> {
    let wheel = if front { "LF" } else { "LR" };
    let read = |file: &str, key: &str| -> Option<f64> {
        pack.lsp(file).ok()?.get(&["CAR_ROOT", "Drive"], key).ok()?.split_whitespace().next()?.parse().ok()
    };
    let get = |key: String| {
        read(&format!("{surface}.lsp"), &key).or_else(|| read("common.lsp", &key)).ok_or_else(|| format!("no {key}"))
    };
    let mu = read("common.lsp", "MidBrakeTempCOF_NGP").ok_or("no MidBrakeTempCOF_NGP")?;
    Ok(torque / (mu * get(format!("BrakePistonArea_{wheel}_NGP"))? * get(format!("BrakeRadiusEff_{wheel}_NGP"))?))
}

/// Peak power (W) of the core's torque curve, every 100 rpm to the limiter (or the curve's last knot).
fn peak_power(car: &Car) -> f64 {
    let Some(curve) = &car.engine.torque else { return 0.0 };
    let limit = car.engine.rev_limit_rpm.unwrap_or_else(|| curve.points.last().map_or(0.0, |k| k[0]));
    let steps = (limit / 100.0).floor() as i64;
    curve
        .points
        .iter()
        .map(|k| k[0])
        .chain((0..=steps).map(|k| k as f64 * 100.0))
        .filter(|r| *r <= limit)
        .map(|rpm| curve.at(rpm) * rpm * std::f64::consts::TAU / 60.0)
        .fold(0.0, f64::max)
}

/// Fills `car` (which must have no `ngp` namespace) from the installed NGP pack nearest it in `peers`: the peer's
/// pack text is taken, the core's values and the encodings the slot table does not own are written into it
/// (`apply`), the result is imported through the slot table, and the source core is overlaid where the import
/// could not claim a value (the fields only a source states). What the core does not state stays the reference
/// pack's, marked at the file's [`Source::Guess`].
pub fn fill_ngp(car: &mut Car, peers: &[Peer]) -> Result<FillReport, String> {
    if car.namespaces.contains_key(crate::NAMESPACE) {
        return Err("the car already has an ngp namespace".into());
    }
    let want = Want::from_core(car)?;
    let peer = nearest_to(peers, &want, 1)?.into_iter().next().ok_or_else(|| "no installed NGP car".to_owned())?;
    // A twist-beam axle's beam is NGP's roll bar (`beam_as_bar`); the filled core keeps the beam and the bar apart.
    let original_bars = [car.axles[0].anti_roll_bar, car.axles[1].anti_roll_bar];
    let source = at_the_wheel(crate::beam_as_bar(car));
    let fresh = || {
        let files = peer.files.iter().map(|(name, block)| (name.clone(), block.text().into_bytes())).collect();
        PackEdit { files, report: FillReport::default() }
    };
    let pack_files = |pack: PackEdit| -> Vec<crate::PackFile> {
        pack.files.into_iter().map(|(name, bytes)| crate::PackFile { name, bytes }).collect()
    };
    // The source's rates are the wheel's (an element at the wheel). On the filled strut they are the element
    // rates `k MR^2`, which the pack states as NGP figures `k MR^2 / factor` (the same wheel rate at init): a first
    // fill gives the geometry, the second writes the rates so (the springs' free lengths with them).
    let stated = source_rates(&source);
    let ours = |f: &str| stated.iter().any(|s| s == f);
    // The two fills of one source car: the first gives the strut geometry, the second writes the rates so. The factors
    // are those of `want` where the pack has them, else of the first surface that does.
    let filled = |stated: &Car, want: Option<&str>| -> Result<PackEdit, String> {
        let heights = [rest_height(stated, false), rest_height(stated, true)];
        let src = &at_the_wheel(crate::beam_as_bar(stated));
        let mut first = fresh();
        apply(src, heights, &mut first)?;
        let first = pack_files(first);
        let (factors, ratios) = (crate::strut_rates::factors(&first), crate::strut_rates::motion_ratios(&first));
        let mut on_strut = src.clone();
        let has = |s: &&&str| factors.contains_key(**s);
        let surface =
            crate::SURFACES.iter().find(|s| Some(**s) == want && has(s)).or_else(|| crate::SURFACES.iter().find(has));
        if let Some(surface) = surface {
            let (f, r) = (factors[surface], ratios[surface]);
            let pack_figure: crate::strut_rates::Factors =
                [(*surface, std::array::from_fn(|w| r[w] * r[w] / f[w]))].into_iter().collect();
            crate::strut_rates::convert_fields(&mut on_strut, &pack_figure, true, &ours)?;
        }
        let mut pack = fresh();
        apply(&on_strut, heights, &mut pack)?;
        Ok(pack)
    };
    // A car with variants or setups drives each surface as its own car (its variant with its default setup): each
    // surface's three files come from a fill of that car, the common file and the rest from the first surface's.
    let mut pack = if car.variants.is_empty() && car.setups.is_empty() {
        filled(car, None)?
    } else {
        let mut whole: Option<PackEdit> = None;
        for s in crate::SURFACES {
            let resolved =
                car.resolve(car.variant_for(s), car.default_setup_for(s)).map_err(|e| format!("{s}: {e}"))?;
            let part = filled(&resolved, Some(s))?;
            match &mut whole {
                None => whole = Some(part),
                Some(whole) => {
                    for name in [format!("{s}.lsp"), format!("r_{s}.lsp"), format!("setups/d_{s}.lsp")] {
                        if let Some(bytes) = part.files.get(&name) {
                            whole.files.insert(name, bytes.clone());
                        }
                    }
                }
            }
        }
        whole.ok_or("no surface")?
    };
    pack.report
        .notes
        .insert(0, format!("reference pack: {} (nearest by drive layout, gear count, mass and power)", peer.name));
    let report = std::mem::take(&mut pack.report);
    let pack_files = pack_files(pack);
    // The source's locks are the core's already, and the pack has them as they stand.
    let imported = crate::import_with(&source.name, &pack_files, false)?;
    let mut out = imported.car;
    let ratio_sources: Vec<(String, Option<Source>)> = ["LF", "RF", "LR", "RR"]
        .iter()
        .map(|w| format!("suspension.{w}.motion_ratio_at_init"))
        .map(|k| (k.clone(), out.provenance.get(&k).cloned()))
        .collect();
    overlay(&mut out, &source);
    // The import reads the joint keys' distance; the fill put the hubs at rest the source's wheelbase apart.
    if source.wheelbase.is_some() {
        out.wheelbase = source.wheelbase;
        out.provenance.insert(
            "wheelbase".into(),
            Source::Derived("the source's: the fill puts the hubs at rest this far apart".into()),
        );
    }
    for (a, bar) in original_bars.into_iter().enumerate() {
        if source.axle_geometry[a].beam_torsional_stiffness.is_some() {
            out.axles[a].anti_roll_bar = bar;
        }
    }
    mark(&mut out, &source, &report);
    for (a, bar) in original_bars.into_iter().enumerate() {
        if source.axle_geometry[a].beam_torsional_stiffness.is_some() && bar.is_none() {
            out.provenance.remove(&format!("axles.{}.anti_roll_bar", ["front", "rear"][a]));
        }
    }
    for field in &stated {
        if out.provenance.contains_key(field) {
            out.provenance.insert(
                field.clone(),
                Source::Derived("AC's wheel rate times the strut's motion ratio squared at init".into()),
            );
        }
    }
    for (key, ratio_source) in ratio_sources {
        match ratio_source {
            Some(s) => out.provenance.insert(key, s),
            None => out.provenance.remove(&key),
        };
    }
    crate::geometry::place_hardpoints(&mut out)?;
    out.source = Some(Source::Guess);
    out.group = source.group.clone();
    out.year = source.year;
    let mut report = report;
    report.reference = peer.name.clone();
    *car = out;
    Ok(report)
}

/// The car with its strut rates at the wheel: the core's element rates over the corner's motion ratio squared (virtual
/// work), the axle's bar over the axle's mean. The fill treats a source's rates as the wheel's (an AC car's motion ratio is
/// 1, so they stand); a source with its own motion ratio gives NGP the same wheel rate this way.
fn at_the_wheel(mut car: Car) -> Car {
    let ratio = |w: usize| {
        car.suspension[w].motion_ratio_at_init.filter(|r| r.is_finite() && *r > 0.2 && *r < 3.0).unwrap_or(1.0)
    };
    let ratios: [f64; 4] = std::array::from_fn(ratio);
    for (w, c) in car.corners.iter_mut().enumerate() {
        let k = 1.0 / (ratios[w] * ratios[w]);
        for v in [
            &mut c.spring_rate,
            &mut c.bump_damping,
            &mut c.rebound_damping,
            &mut c.fast_bump_damping,
            &mut c.fast_rebound_damping,
            &mut c.helper_spring_rate,
            &mut c.bump_stop_rate,
            &mut c.bump_stop_damping,
            &mut c.bump_stop_damping_rebound,
        ] {
            *v = v.map(|x| x * k);
        }
    }
    for (a, axle) in car.axles.iter_mut().enumerate() {
        let mr = (ratios[2 * a] + ratios[2 * a + 1]) / 2.0;
        axle.anti_roll_bar = axle.anti_roll_bar.map(|x| x / (mr * mr));
    }
    car
}

/// The rate fields the source states (`strut_rates::FIELDS`).
fn source_rates(source: &Car) -> Vec<String> {
    let json = serde_json::to_value(source).unwrap_or_default();
    crate::strut_rates::FIELDS
        .iter()
        .filter(|f| {
            let segs: Vec<&str> = f.split('.').collect();
            let index = match segs[0] {
                "corners" => ["LF", "RF", "LR", "RR"].iter().position(|w| *w == segs[1]),
                _ => ["front", "rear"].iter().position(|a| *a == segs[1]),
            };
            index.is_some_and(|i| json.pointer(&format!("/{}/{i}/{}", segs[0], segs[2])).is_some_and(|v| !v.is_null()))
        })
        .cloned()
        .collect()
}

/// The imported car gains the source core's values the pack text could not carry back: the fields no slot owns
/// (hardpoints, tyre sizes, discs, the brake torque total and shares, the steering ratio, static camber, the
/// engine's mass) and any slot value the import left unclaimed. A claimed value (read back from the written text)
/// stays the import's, so the round trip through text is the old adapter's.
fn overlay(out: &mut Car, source: &Car) {
    if out.mass.is_none() {
        out.mass = source.mass;
    }
    if out.inertia.is_none() {
        out.inertia = source.inertia;
    }
    if out.tyre_radius.is_none() {
        out.tyre_radius = source.tyre_radius;
    }
    if out.aero.frontal_area.is_none() {
        out.aero.frontal_area = source.aero.frontal_area;
    }
    if out.aero.drag_coefficient.is_none() {
        out.aero.drag_coefficient = source.aero.drag_coefficient;
    }
    if out.aero.downforce.is_none() {
        out.aero.downforce = source.aero.downforce;
    }
    if out.engine.torque.is_none() {
        out.engine.torque = source.engine.torque.clone();
    }
    if out.engine.idle_rpm.is_none() {
        out.engine.idle_rpm = source.engine.idle_rpm;
    }
    if out.engine.rev_limit_rpm.is_none() {
        out.engine.rev_limit_rpm = source.engine.rev_limit_rpm;
    }
    if out.engine.inertia.is_none() {
        out.engine.inertia = source.engine.inertia;
    }
    if out.engine.displacement.is_none() {
        out.engine.displacement = source.engine.displacement;
    }
    out.engine.mass = source.engine.mass;
    if out.driveline.layout.is_none() {
        out.driveline.layout = source.driveline.layout;
    }
    if out.driveline.gear_ratios.is_empty() {
        out.driveline.gear_ratios = source.driveline.gear_ratios.clone();
    }
    if out.driveline.reverse_ratio.is_none() {
        out.driveline.reverse_ratio = source.driveline.reverse_ratio;
    }
    if out.driveline.final_drive.is_none() {
        out.driveline.final_drive = source.driveline.final_drive;
    }
    if out.driveline.rear_torque_split.is_none() {
        out.driveline.rear_torque_split = source.driveline.rear_torque_split;
    }
    if out.driveline.efficiency.is_none() {
        out.driveline.efficiency = source.driveline.efficiency;
    }
    if out.driveline.gearbox_inertia.is_none() {
        out.driveline.gearbox_inertia = source.driveline.gearbox_inertia;
    }
    if out.driveline.gear_engage_time.is_none() {
        out.driveline.gear_engage_time = source.driveline.gear_engage_time;
    }
    if out.driveline.gear_disengage_time.is_none() {
        out.driveline.gear_disengage_time = source.driveline.gear_disengage_time;
    }
    if out.driveline.shift_latency.is_none() {
        out.driveline.shift_latency = source.driveline.shift_latency;
    }
    // No pack key carries these: the source's stand (AC's clutch and whole-shift times; the reference pack's phase
    // times above take the source's shift length).
    out.driveline.gearbox_kind = source.driveline.gearbox_kind;
    out.driveline.gear_engagement = source.driveline.gear_engagement;
    out.driveline.shift_time_up = source.driveline.shift_time_up;
    out.driveline.shift_time_down = source.driveline.shift_time_down;
    out.driveline.clutch_capacity = source.driveline.clutch_capacity;
    out.steering.road_wheel_lock_rad = source.steering.road_wheel_lock_rad;
    for g in 0..3 {
        let (d_out, d_src) = (out.driveline.diffs.get_mut(g), source.driveline.diffs.get(g));
        if d_out.preload_torque.is_none() {
            d_out.preload_torque = d_src.preload_torque;
        }
        if d_out.scale_torque.is_none() {
            d_out.scale_torque = d_src.scale_torque;
        }
        if d_out.lock_power.is_none() {
            d_out.lock_power = d_src.lock_power;
        }
        if d_out.lock_coast.is_none() {
            d_out.lock_coast = d_src.lock_coast;
        }
        if d_out.lock_throttle.is_none() {
            d_out.lock_throttle = d_src.lock_throttle.clone();
        }
        if d_out.lock_brake.is_none() {
            d_out.lock_brake = d_src.lock_brake.clone();
        }
        if d_out.lock_speed.is_none() {
            d_out.lock_speed = d_src.lock_speed.clone();
        }
    }
    out.brakes.total_torque = source.brakes.total_torque;
    out.brakes.front_share = source.brakes.front_share;
    out.brakes.handbrake_torque = source.brakes.handbrake_torque;
    out.brakes.disc_radius = source.brakes.disc_radius;
    out.brakes.disc_mass = source.brakes.disc_mass;
    if out.brakes.pad_friction.is_none() {
        out.brakes.pad_friction = source.brakes.pad_friction;
    }
    for w in 0..4 {
        if out.brakes.wheels[w].effective_radius.is_none() {
            out.brakes.wheels[w].effective_radius = source.brakes.wheels[w].effective_radius;
        }
        if out.brakes.wheels[w].piston_area.is_none() {
            out.brakes.wheels[w].piston_area = source.brakes.wheels[w].piston_area;
        }
        if out.corners[w].unsprung_mass.is_none() {
            out.corners[w].unsprung_mass = source.corners[w].unsprung_mass;
        }
        for (o, s) in [
            (&mut out.corners[w].spring_rate, &source.corners[w].spring_rate),
            (&mut out.corners[w].bump_damping, &source.corners[w].bump_damping),
            (&mut out.corners[w].rebound_damping, &source.corners[w].rebound_damping),
            (&mut out.corners[w].fast_bump_damping, &source.corners[w].fast_bump_damping),
            (&mut out.corners[w].fast_bump_threshold, &source.corners[w].fast_bump_threshold),
            (&mut out.corners[w].fast_rebound_damping, &source.corners[w].fast_rebound_damping),
            (&mut out.corners[w].fast_rebound_threshold, &source.corners[w].fast_rebound_threshold),
            (&mut out.corners[w].spring_free_strut_length, &source.corners[w].spring_free_strut_length),
            (&mut out.corners[w].helper_spring_span, &source.corners[w].helper_spring_span),
            (&mut out.corners[w].helper_spring_rate, &source.corners[w].helper_spring_rate),
            (&mut out.corners[w].bump_stop_length, &source.corners[w].bump_stop_length),
            (&mut out.corners[w].droop_stop_length, &source.corners[w].droop_stop_length),
            (&mut out.corners[w].bump_stop_rate, &source.corners[w].bump_stop_rate),
            (&mut out.corners[w].bump_stop_damping, &source.corners[w].bump_stop_damping),
            (&mut out.corners[w].bump_stop_damping_rebound, &source.corners[w].bump_stop_damping_rebound),
        ] {
            if o.is_none() {
                *o = *s;
            }
        }
    }
    for a in 0..2 {
        if out.brakes.max_pressure[a].is_none() {
            out.brakes.max_pressure[a] = source.brakes.max_pressure[a];
        }
        for (o, s) in [(&mut out.axles[a].anti_roll_bar, &source.axles[a].anti_roll_bar)] {
            if o.is_none() {
                *o = *s;
            }
        }
        out.axles[a].static_camber_deg = source.axles[a].static_camber_deg;
    }
    if out.steering.steering_wheel_lock_rad.is_none() {
        out.steering.steering_wheel_lock_rad = source.steering.steering_wheel_lock_rad;
    }
    if out.steering.rack_travel_per_turn.is_none() {
        out.steering.rack_travel_per_turn = source.steering.rack_travel_per_turn;
    }
    out.steering.ratio = source.steering.ratio;
    // The source's tyres, with the import's figures where the source states none (the pack's text holds them:
    // the hub offset its hub points carry, the carcass and tread the reference tyre's).
    for (t, s) in out.tyres.iter_mut().zip(&source.tyres) {
        let (mut merged, import) =
            (serde_json::to_value(s).unwrap_or_default(), serde_json::to_value(&*t).unwrap_or_default());
        if let (Some(m), Some(i)) = (merged.as_object_mut(), import.as_object()) {
            for (k, v) in i {
                if m.get(k).is_none_or(|x| x.is_null()) {
                    m.insert(k.clone(), v.clone());
                }
            }
        }
        *t = serde_json::from_value(merged).unwrap_or_else(|_| s.clone());
    }
    out.axle_geometry = source.axle_geometry.clone();
}

/// Where each core field of a filled car came from: the source's own marks first (the importer's), then the
/// fill's — a value computed with a reference pack's in it, or fitted onto its linkage. A field with no mark
/// has the file's source (the reference pack supplied it).
fn mark(car: &mut Car, source: &Car, report: &FillReport) {
    for (field, s) in &source.provenance {
        car.provenance.insert(field.clone(), s.clone());
    }
    // Presence is judged on the tarmac-resolved car: a field a patch carries is present on that surface.
    let peer = {
        let variant = car.variant_for("tarmac").map(str::to_owned);
        let setup = variant
            .as_ref()
            .and_then(|v| car.setups.contains_key(&format!("default-{v}")).then(|| format!("default-{v}")));
        car.resolve(variant.as_deref(), setup.as_deref()).unwrap_or_else(|_| car.clone())
    };
    let derived = |rule: &str| Source::Derived(rule.to_owned());
    let mut mark = |field: &str, s: Source| {
        car.provenance.insert(field.to_owned(), s);
    };
    if source.mass.is_some() && car.mass.is_some() {
        mark("mass", Source::Ac);
    }
    if source.inertia.is_some() && car.inertia.is_some() {
        mark("inertia", derived("the body's box from car.ini [BASIC] INERTIA dimensions, and the hubs"));
    }
    if source.cg.is_some() && car.cg.is_some() {
        mark("cg", derived("the body's from CG_LOCATION and BASEY, and the hubs"));
    }
    if source.tyre_radius.is_some() && car.tyre_radius.is_some() {
        mark("tyre_radius", Source::Ac);
    }
    if source.aero.frontal_area.is_some() && car.aero.frontal_area.is_some() {
        mark("aero.frontal_area", derived("the model's projected outline (frontal_area)"));
    }
    if (source.aero.drag_coefficient.is_some() || source.aero.drag_area.is_some())
        && car.aero.drag_coefficient.is_some()
    {
        mark(
            "aero.drag_coefficient",
            derived(if source.aero.frontal_area.is_some() {
                "drag area over frontal area"
            } else {
                "drag area over the reference pack's frontal area"
            }),
        );
    }
    if source.aero.downforce.is_some() && car.aero.downforce.is_some() {
        mark(
            "aero.downforce",
            derived(
                "each wing's 0.5 rho (150 km/h)^2 CL chord span at its ANGLE, shared between the axles by position",
            ),
        );
    }
    if source.engine.torque.is_some() && car.engine.torque.is_some() {
        mark("engine.torque", derived("AC torque curve on 16 knots, scaled by the reference MaxTorque ratio"));
    }
    for field in ["idle_rpm", "rev_limit_rpm", "inertia"] {
        let present = match field {
            "idle_rpm" => source.engine.idle_rpm.is_some() && car.engine.idle_rpm.is_some(),
            "rev_limit_rpm" => source.engine.rev_limit_rpm.is_some() && car.engine.rev_limit_rpm.is_some(),
            _ => source.engine.inertia.is_some() && car.engine.inertia.is_some(),
        };
        if present {
            mark(&format!("engine.{field}"), Source::Ac);
        }
    }
    if source.driveline.rear_torque_split.is_some() && car.driveline.rear_torque_split.is_some() {
        mark("driveline.rear_torque_split", derived("TorqueSplit_NGP over 100, for drivetrain type 7"));
    }
    if source.steering.steering_wheel_lock_rad.is_some() && car.steering.steering_wheel_lock_rad.is_some() {
        mark("steering.steering_wheel_lock_rad", Source::Ac);
    }
    if report.fitted[0] && source.steering.ratio.is_some() && car.steering.rack_travel_per_turn.is_some() {
        mark("steering.rack_travel_per_turn", derived("the fitted front linkage's steering gain and STEER_RATIO"));
    }
    let wheels = ["LF", "RF", "LR", "RR"];
    for (w, name) in wheels.iter().enumerate() {
        let corner = &peer.corners[w];
        let src = &source.corners[w];
        if src.unsprung_mass.is_some() && corner.unsprung_mass.is_some() {
            mark(&format!("corners.{name}.unsprung_mass"), Source::Ac);
        }
        for (field, from_src, present) in [
            ("spring_rate", src.spring_rate.is_some(), corner.spring_rate.is_some()),
            ("bump_damping", src.bump_damping.is_some(), corner.bump_damping.is_some()),
            ("rebound_damping", src.rebound_damping.is_some(), corner.rebound_damping.is_some()),
            ("fast_bump_damping", src.fast_bump_damping.is_some(), corner.fast_bump_damping.is_some()),
            ("fast_bump_threshold", src.fast_bump_threshold.is_some(), corner.fast_bump_threshold.is_some()),
        ] {
            if from_src && present {
                mark(&format!("corners.{name}.{field}"), Source::Ac);
            }
        }
        if source.brakes.disc_radius[w / 2].is_some() && peer.brakes.wheels[w].effective_radius.is_some() {
            mark(
                &format!("brakes.wheels.{name}.effective_radius"),
                derived("0.81 of the derived disc outer radius (0.75 of the rim radius)"),
            );
        }
        if report.fitted[w / 2] {
            let fit = derived("strut fit of the AC linkage (geometry)");
            let s = &peer.suspension[w];
            for (field, present) in [
                ("lower_arm_pivot", s.lower_arm_pivot.is_some()),
                ("lower_arm_axis", s.lower_arm_axis.is_some()),
                ("lower_arm_length", s.lower_arm_length.is_some()),
                ("rack_end", s.rack_end.is_some()),
                ("tie_rod_length", s.tie_rod_length.is_some()),
                ("top_mount_choice", s.top_mount_choice.is_some()),
                ("platform_height", s.platform_height.is_some()),
                ("top_mounts", !s.top_mounts.is_empty()),
            ] {
                if present {
                    let rule = if field == "top_mounts" {
                        derived("strut fit of the AC linkage (geometry); mounts past the first are the reference's")
                    } else {
                        fit.clone()
                    };
                    mark(&format!("suspension.{name}.{field}"), rule);
                }
            }
        }
        if peer.suspension[w].axle_inclination.is_some() {
            if report.fitted[w / 2] {
                mark(&format!("suspension.{name}.axle_inclination"), derived("strut fit of the AC linkage (geometry)"));
            } else if report.camber_solved[w] {
                mark(
                    &format!("suspension.{name}.axle_inclination"),
                    derived("solved for AC's static camber on the reference linkage"),
                );
            }
        }
    }
    for (name, a) in [("front", 0usize), ("rear", 1)] {
        let setup = &peer.axles[a];
        let src = &source.axles[a];
        if src.anti_roll_bar.is_some() && setup.anti_roll_bar.is_some() {
            mark(&format!("axles.{name}.anti_roll_bar"), Source::Ac);
        }
        for w in 2 * a..2 * a + 2 {
            if source.corners[w].bump_stop_rate.is_some() && peer.corners[w].bump_stop_rate.is_some() {
                mark(&format!("corners.{}.bump_stop_rate", ["LF", "RF", "LR", "RR"][w]), Source::Ac);
            }
        }
        for w in 2 * a..2 * a + 2 {
            let wheel = ["LF", "RF", "LR", "RR"][w];
            if source.corners[w].fast_rebound_damping.is_some() && peer.corners[w].fast_rebound_damping.is_some() {
                mark(&format!("corners.{wheel}.fast_rebound_damping"), Source::Ac);
            }
            if source.corners[w].fast_rebound_threshold.is_some() && peer.corners[w].fast_rebound_threshold.is_some() {
                mark(&format!("corners.{wheel}.fast_rebound_threshold"), Source::Ac);
            }
        }
    }
    if peer.brakes.max_pressure[0].is_some() {
        mark(
            "brakes.max_pressure.front",
            derived(
                "AC MAX_TORQUE x FRONT_SHARE solved at the reference pad friction, piston area and effective radius",
            ),
        );
    }
    if peer.brakes.max_pressure[1].is_some() {
        mark(
            "brakes.max_pressure.rear",
            derived(
                "AC MAX_TORQUE x (1 - FRONT_SHARE) solved at the reference pad friction, piston area and effective radius",
            ),
        );
    }
    let (front_d, rear_d, centre_d) = match source.driveline.layout {
        Some(Layout::Fwd) => (Some(&source.driveline.diffs.front), None, None),
        Some(Layout::Rwd) => (None, Some(&source.driveline.diffs.rear), None),
        _ => (
            Some(&source.driveline.diffs.front),
            Some(&source.driveline.diffs.rear),
            Some(&source.driveline.diffs.centre),
        ),
    };
    for (name, d, locks) in [
        ("front", &front_d, &peer.driveline.diffs.front),
        ("rear", &rear_d, &peer.driveline.diffs.rear),
        ("centre", &centre_d, &peer.driveline.diffs.centre),
    ] {
        let Some(d) = d else { continue };
        let centre = name == "centre";
        if d.lock_power.is_some() && locks.lock_power.is_some() {
            mark(
                &format!("driveline.diffs.{name}.lock_power"),
                if centre {
                    derived("AC centre lock with its preload as a share of peak torque, on the reference map shape")
                } else {
                    Source::Ac
                },
            );
        }
        if d.lock_coast.is_some() && locks.lock_coast.is_some() {
            mark(
                &format!("driveline.diffs.{name}.lock_coast"),
                if centre {
                    derived("AC centre lock with its preload as a share of peak torque, on the reference map shape")
                } else {
                    Source::Ac
                },
            );
        }
    }
}

fn apply(car: &Car, heights: [Option<f64>; 2], pack: &mut PackEdit) -> Result<(), String> {
    let gears = car.driveline.gear_ratios.len();
    let limiter = car.engine.rev_limit_rpm.ok_or("no rev limit in the core")?;
    let (rpm, shape, peak) = torque_table(car)?;
    // The core's lock is the steering wheel's angle in radians; NGP's keys are turns.
    let steer_turns = car.steering.steering_wheel_lock_rad.map(|rad| rad / std::f64::consts::TAU);
    if steer_turns.is_none() {
        pack.report.notes.push("no CONTROLS/STEER_LOCK in car.ini: the baseline's steering lock stays".into());
    }
    let mass = car.mass.ok_or("no mass in the core")?;
    let inv_mass = 1.0 / mass;
    let inertia = car.inertia.map(inverse_inertia);
    // NGP's `y` runs forward negative from the rear axle.
    let cg_y = car.cg.map(|c| -c[0]);
    let radius = car.tyres[0].radius.or(car.tyre_radius);
    let layout = car.driveline.layout.ok_or("no drive layout in the core")?;

    pack.edit("r_tarmac.lsp", |e| {
        let peer_layout = nibble(e.get_f64(&[], "Features_NGP")?);
        let want = match layout {
            Layout::Fwd => 4..=4,
            Layout::Rwd => 5..=5,
            Layout::Awd => 6..=7,
        };
        if !want.contains(&peer_layout) {
            return Err(format!(
                "the baseline's drive layout (Features_NGP {peer_layout}) is not the car's ({layout:?})"
            ));
        }
        Ok(())
    })?;
    let mut donor_wheelbase = 0.0;
    pack.edit("tarmac.lsp", |e| {
        let (front, rear) = (
            e.vec3(&["CAR_WHEEL_LF"], "vecDriveAxleJointPos_VF")?,
            e.vec3(&["CAR_WHEEL_LB"], "vecDriveAxleJointPos_VF")?,
        );
        donor_wheelbase = rear[1] - front[1];
        Ok(())
    })?;
    let wheelbase = car.wheelbase.unwrap_or(donor_wheelbase);
    let front_weight = match car.cg {
        Some(cg) if wheelbase > 0.0 => cg[0] / wheelbase,
        _ => {
            // The reference pack's own front weight, from its centre of gravity (NGP y forward negative).
            let text = pack.lsp("common.lsp")?;
            let peer_cg_y = text
                .get(&["CAR_BODY"], "vecCenterOfGravity")
                .ok()
                .and_then(|v| v.split_whitespace().nth(1).and_then(|t| t.parse::<f64>().ok()))
                .unwrap_or(0.0);
            if donor_wheelbase > 0.0 {
                -peer_cg_y / donor_wheelbase
            } else {
                0.5
            }
        }
    };
    let torque_scale = {
        let r = pack.lsp("r_tarmac.lsp")?;
        let top = (0..20)
            .filter_map(|k| r.get(&["CarOptions"], &format!("Tq{:02}", k * 5)).ok()?.parse::<f64>().ok())
            .fold(0.0, f64::max);
        let max = r.get(&["EngineOptions"], "MaxTorque_NGP").ok();
        max.and_then(|m| m.parse::<f64>().ok()).zip(Some(top)).filter(|(_, t)| *t > 0.0).map_or(1.0, |(m, t)| m / t)
    };
    pack.report.notes.push(format!(
        "peak torque {peak:.0} N·m at the crank, scaled by the baseline's MaxTorque/table ratio {torque_scale:.3}"
    ));
    // The drag area the core states (Cd x A, or the stated drag area when the source gave no frontal area).
    let drag_area = car.aero.cd_a();
    // Per wheel: the core's brake torque is the car's, the front share the front axle's part of it; the handbrake
    // torque is the rear axle's.
    let brakes = &car.brakes;
    let (front_t, rear_t) = match brakes.total_torque {
        Some(total) => {
            let share = brakes.front_share.ok_or("brake torque without a front share in the core")?;
            (Some(total * share / 2.0), Some(total * (1.0 - share) / 2.0))
        }
        None => {
            pack.report.notes.push("no brake torque in the core: the reference pack's brake pressures stay".into());
            (None, None)
        }
    };
    let handbrake_torque = brakes.handbrake_torque;

    for (name, a) in [("front", 0usize), ("rear", 1)] {
        let c = &car.corners[2 * a];
        if c.spring_rate.is_none() || c.bump_damping.is_none() || c.rebound_damping.is_none() {
            let kind_name = car.axle_geometry[a].kind_name.as_deref().unwrap_or("unknown");
            pack.report.notes.push(format!(
                "{name} {kind_name} axle gives no wheel rate or damping the conversion can use (a corner spring on a lever, or a damper table): the baseline's stay"
            ));
        }
    }
    // The suspension from the core's hardpoints. An axle the generator refuses (a live axle, a linkage with no
    // strut equivalent) keeps the baseline's, with a note.
    let hub_offset =
        pack.lsp("tarmac.lsp")?.get(&["CAR_WHEEL_LF", "Tyre"], "HubOffset_NGP")?.trim().parse().unwrap_or(-0.045);
    let params = Params { hub_offset, ..Params::default() };
    let mut axles: [Option<[WheelGeometry; 2]>; 2] = [None, None];
    for (i, name) in ["front", "rear"].into_iter().enumerate() {
        let sane = |g: [WheelGeometry; 2]| match g[0].wheel_axis_inclination {
            a if a.abs() > 0.6 => Err(format!("the wheels' axle inclination ({a:+.3} rad) is out of range")),
            _ => Ok(g),
        };
        match axle_geometry(car, i == 1, &params, heights[i]).and_then(sane) {
            Ok(g) => {
                let fit = g[0].fit;
                pack.report.notes.push(format!(
                    "{name} suspension as a strut: over 80 mm either way camber within {:.2} deg, toe {:.2} deg, track {:.1} mm",
                    fit.camber_deg, fit.toe_deg, fit.track_mm
                ));
                axles[i] = Some(g);
                pack.report.fitted[i] = true;
            }
            Err(e) => pack.report.notes.push(format!("{name} suspension kept from the baseline: {e}")),
        }
    }
    // An axle kept from the baseline is rested at the default strut travel: the axle inclination that gives the
    // core's static camber there (and the steering rod's length that gives its static toe, where it states one); the
    // spring's free length is then set for the car's load and rate.
    // `(travel, inclination, wheel rise per travel, steering rod length)` per wheel.
    type Rest = (f64, f64, f64, Option<f64>);
    let mut kept: [Option<Rest>; 4] = [None; 4];
    if axles.iter().any(Option::is_none) {
        let (tarmac, setup, opts) =
            (pack.lsp("tarmac.lsp")?, pack.lsp("setups/d_tarmac.lsp")?, pack.lsp("r_tarmac.lsp")?);
        for (i, (_, _, _, front)) in WHEELS.into_iter().enumerate().step_by(2) {
            let axle = usize::from(!front);
            if axles[axle].is_some() {
                continue;
            }
            let name = ["front", "rear"][axle];
            let solved = (|| -> Result<Rest, String> {
                let target = car.axles[axle].static_camber_deg.ok_or("no static camber in the core")?;
                let mut g = from_pack(&tarmac, &setup, &opts, i)?;
                let t = params.static_travel;
                let mut a = g.wheel_axis_inclination;
                // The static toe (per wheel, toe-in positive; the pose's is toe-out) is the steering rod's length:
                // a secant step on it beside the camber's on the inclination.
                let toe_out = car.axles[axle].static_toe_deg.map(|t| -t);
                for _ in 0..8 {
                    g.wheel_axis_inclination = a;
                    a -= (target - pose(&g, t, 0.0).camber_deg()).to_radians();
                    if let Some(want) = toe_out {
                        let at = |g: &WheelGeometry| pose(g, t, 0.0).toe_out_deg();
                        let slope = {
                            let h = 1e-4;
                            let (mut up, mut down) = (g.clone(), g.clone());
                            up.steering_rod_length += h;
                            down.steering_rod_length -= h;
                            (at(&up) - at(&down)) / (2.0 * h)
                        };
                        if slope.abs() < 1.0 {
                            return Err("the steering rod's length does not move the toe".into());
                        }
                        g.steering_rod_length -= (at(&g) - want) / slope;
                    }
                }
                g.wheel_axis_inclination = a;
                if (pose(&g, t, 0.0).camber_deg() - target).abs() > 0.05
                    || (a - g.wheel_axis_inclination).abs() > 1.0
                    || toe_out.is_some_and(|want| (pose(&g, t, 0.0).toe_out_deg() - want).abs() > 0.01)
                {
                    return Err("the camber and toe do not settle on the baseline's linkage".into());
                }
                let dz = (pose(&g, t + 1e-4, 0.0).wheel_centre[2] - pose(&g, t - 1e-4, 0.0).wheel_centre[2]) / 2e-4;
                Ok((t, a, dz, toe_out.map(|_| g.steering_rod_length)))
            })();
            match solved {
                Ok(k) => {
                    (kept[i], kept[i + 1]) = (Some(k), Some(k));
                    (pack.report.camber_solved[i], pack.report.camber_solved[i + 1]) = (true, true);
                }
                Err(e) => pack
                    .report
                    .notes
                    .push(format!("{name} springs and camber left as the baseline's (no rest pose to rebuild: {e})")),
            }
        }
    }
    // A kept axle is moved as a whole (its body points and top mounts together, so its linkage keeps its shape): the front
    // along the car so the hubs at rest stand the core's wheelbase apart (the keys' own `y` distance, `donor_wheelbase`,
    // is not it: the joints are not at the hubs), and each wheel across to the core's track. The hubs are posed as the
    // physics rests them (`vecPosOffset_NGP` is not read).
    let (tarmac, setup, opts) = (pack.lsp("tarmac.lsp")?, pack.lsp("setups/d_tarmac.lsp")?, pack.lsp("r_tarmac.lsp")?);
    let hub = |i: usize| -> Result<V3, String> {
        Ok(match (&axles[i / 2], kept[i]) {
            (Some(pair), _) => pose(&pair[i % 2], pair[i % 2].static_travel, 0.0).wheel_centre,
            (None, rest) => {
                let mut g = from_pack(&tarmac, &setup, &opts, i)?;
                let (travel, inclination) =
                    rest.map_or((params.static_travel, g.wheel_axis_inclination), |k| (k.0, k.1));
                g.wheel_axis_inclination = inclination;
                if let Some(rod) = rest.and_then(|k| k.3) {
                    g.steering_rod_length = rod;
                }
                pose(&g, travel, 0.0).wheel_centre
            }
        })
    };
    let (mut dy, mut dx) = (0.0, [0.0; 4]);
    if axles[0].is_none() {
        dy = match (hub(0), hub(2)) {
            (Ok(front), Ok(rear)) => -(wheelbase - (rear[1] - front[1])),
            _ => -(wheelbase - donor_wheelbase),
        };
        pack.report.notes.push(format!(
            "wheelbase {wheelbase:.3} m (baseline's keys {donor_wheelbase:.3}): the front axle moves {dy:+.3} m in y so the hubs at rest stand {wheelbase:.3} m apart"
        ));
    }
    for i in 0..4 {
        if axles[i / 2].is_some() {
            continue;
        }
        let Some(track) = car.axle_geometry[i / 2].track else { continue };
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        match hub(i) {
            Ok(h) => dx[i] = side * track / 2.0 - h[0],
            Err(e) => pack.report.notes.push(format!("wheel {i}'s track left as the baseline's: {e}")),
        }
    }
    if dx.iter().any(|d| *d != 0.0) {
        pack.report.notes.push(format!(
            "kept axles move across to the core's track: {:+.3} {:+.3} {:+.3} {:+.3} m",
            dx[0], dx[1], dx[2], dx[3]
        ));
    }
    // The centre of gravity's height: NGP's key is in the vehicle frame, whose origin the strut run puts a ride height
    // over the ground, so the core's ground-referenced height is the key less where the ground is at the CG's place.
    // The ground is at `ground_z` under a generated axle, and a loaded tyre radius under a kept axle's rest hub.
    let ground_z = |a: usize| -> Option<f64> {
        if axles[a].is_some() {
            return Some(params.ground_z);
        }
        let tyre = &car.tyres[a];
        let (radius, k) = (tyre.radius.or(car.tyre_radius)?, tyre.vertical_stiffness?);
        let share = if a == 0 { front_weight } else { 1.0 - front_weight };
        Some(hub(2 * a).ok()?[2] - (radius - mass * 9.81 * share / 2.0 / k))
    };
    let cg_z = match (car.cg, ground_z(0).zip(ground_z(1))) {
        (Some(cg), Some((front, rear))) if wheelbase > 0.0 => {
            let z = cg[2] + rear + (front - rear) * cg[0] / wheelbase;
            pack.report.notes.push(format!("centre of gravity {:.4} m over the ground: the key's z is {z:.4}", cg[2]));
            Some(z)
        }
        _ => {
            pack.report.notes.push("centre of gravity height left as the reference's (no height, tyre radius or vertical stiffness in the core)".into());
            None
        }
    };
    // Wheel angle per metre of rack (left wheel) sets the rack's travel per turn: the lock's wheel angle over the gain.
    let rack_ratio = axles[0].as_ref().zip(car.steering.ratio).map(|([l, _], ratio)| {
        let gain = steering_gain(l);
        -gain.signum() * 360.0 / (ratio.abs() * gain.abs())
    });
    if let Some(r) = rack_ratio {
        pack.report.notes.push(format!("SteeringRackRatio {r:+.4} from the front linkage's steering gain"));
    }

    // The discs (core's or reference's): the brake pressures below are solved with their radius.
    let discs = match (brakes.disc_radius, brakes.disc_mass) {
        ([Some(rf), Some(rr)], [Some(mf), Some(mr)]) => Some(([rf, rr], [mf, mr])),
        _ => None,
    };
    if discs.is_none() {
        pack.report.notes.push("no brake discs in the core: the reference's discs stay".into());
    }
    for file in std::iter::once("common.lsp".to_owned()).chain(SURFACES.map(|s| format!("{s}.lsp"))) {
        pack.edit(&file, |e| {
            let Some(([radius_f, radius_r], [mass_f, mass_r])) = discs else { return Ok(()) };
            for (wheel, radius, mass) in
                [("LF", radius_f, mass_f), ("RF", radius_f, mass_f), ("LR", radius_r, mass_r), ("RR", radius_r, mass_r)]
            {
                let p = ["CAR_ROOT", "Drive"];
                let (effective, plate) = brake_disc_keys(radius);
                e.set_if(&p, &format!("BrakeMass_{wheel}_NGP"), mass)?;
                e.set_if(&p, &format!("BrakeRadiusEff_{wheel}_NGP"), effective)?;
                e.set_if(&p, &format!("BrakePlateArea_{wheel}_NGP"), plate)?;
                e.set_if(&p, &format!("BrakeVentArea_{wheel}_NGP"), plate * VENT_TO_PLATE)?;
            }
            Ok(())
        })?;
    }
    let handbrake_pressure = match handbrake_torque {
        Some(t) if t > 0.0 => Some(brake_pressure(pack, "tarmac", false, t / 2.0)?),
        _ => None,
    };

    pack.edit("common.lsp", |e| {
        if let Some(cg_y) = cg_y {
            e.set_ref(&["CAR_BODY"], "vecCenterOfGravity", &{
                let [x, _, z] = e.vec3(&["CAR_BODY"], "vecCenterOfGravity")?;
                format!("{} {} {}", n(x), n(cg_y), n(cg_z.unwrap_or(z)))
            })?;
        }
        e.num(&["CAR_ROOT"], "InverseMass", inv_mass)?;
        if let Some(inertia) = inertia {
            e.set(&["CAR_ROOT"], "vecLocalInverseInertiaDiagonal", &inertia.map(n).join(" "))?;
        }
        if let Some(radius) = radius {
            e.num(&["CAR_ROOT"], "EffWheelRadius", radius)?;
        }
        if let Some(t) = steer_turns {
            e.num(&["CAR_ROOT"], "MaxSteeringLock", t)?;
        }
        if let Some(r) = rack_ratio {
            e.num(&["CAR_ROOT"], "SteeringRackRatio", r)?;
        }
        // The frontal area, m² (NGP's `FrontArea`) where the core has it, else the reference's; `Cd` as stored
        // (the importer computed it from the drag area), or the drag area over the reference's area, each in
        // NGP's unit: the true Cd times NGP's reference density (`slots::Conv::DragDensity`).
        match (car.aero.frontal_area, drag_area) {
            (Some(area), Some(_drag)) => {
                e.num(&["CAR_ROOT"], "FrontArea", area)?;
                if let Some(cd) = car.aero.drag_coefficient {
                    e.num(&["CAR_ROOT"], "DragCoefficient", cd * slots::NGP_DRAG_REFERENCE_DENSITY)?;
                }
            }
            (Some(area), None) => {
                e.num(&["CAR_ROOT"], "FrontArea", area)?;
            }
            (None, Some(drag)) => {
                let area = e.get_f64(&["CAR_ROOT"], "FrontArea")?;
                e.num_ref(&["CAR_ROOT"], "DragCoefficient", drag / area * slots::NGP_DRAG_REFERENCE_DENSITY)?;
            }
            (None, None) => {}
        }
        // Downforce: NGP's two forces are the car's at 150 km/h (`Downforce::reference_speed` scales to it by the
        // square of the speed).
        if let Some(d) = car.aero.downforce {
            let scale = (NGP_DOWNFORCE_SPEED / d.reference_speed).powi(2);
            write_downforce(e, d.front * scale, d.rear * scale)?;
        }
        // The engine's size: NGP's `CylinderVolume_NGP` is a quarter of the displacement on every car, whatever its
        // cylinder count, and `EngineMass_NGP` its thermal mass, 20 kg per litre of displacement in every installed pack.
        if let Some(v) = car.engine.displacement {
            e.set_if(&["CAR_ROOT", "Engine"], "CylinderVolume_NGP", v / 4.0)?;
        }
        if let Some(v) = car.engine.inlet_area {
            e.set_if(&["CAR_ROOT", "Engine"], "InletPipeArea_NGP", v)?;
        }
        if let Some(v) = car.engine.torque_cut {
            e.set_if(&["CAR_ROOT", "Engine"], "TorqueCut_NGP", v)?;
        }
        if let Some(turbo) = car.engine.turbo {
            // Every pack carries 10 (NA) or 11 (turbo): bit 0 is the turbo flag the init keeps.
            e.set_if(&["CAR_ROOT", "Engine"], "EngineType_NGP", if turbo { 11.0 } else { 10.0 })?;
        }
        if let Some(m) = car.engine.mass {
            e.set_if(&["CAR_ROOT", "Engine"], "EngineMass_NGP", m * ENGINE_THERMAL_SHARE)?;
        }
        for k in 0..KNOTS {
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_RPM_NGP"), rpm[k])?;
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_NGP"), shape[k])?;
        }
        let donor_limit = e.get_f64(&["CAR_ROOT", "ControlUnit"], "RPMLimit")?;
        e.num(&["CAR_ROOT", "ControlUnit"], "RPMLimit", limiter)?;
        write_shift_tables(e, gears, limiter / donor_limit)?;
        if let Some(inertia) = car.engine.inertia {
            e.num(&["CAR_ROOT", "Drive"], "EngineInertia", inertia)?;
        }
        if let Some(p) = handbrake_pressure {
            e.num_ref(&["CAR_ROOT", "Drive"], "MaxHandbrakePressure", p.round())?;
        }
        Ok(())
    })?;

    for s in SURFACES {
        let pf = front_t.map(|t| brake_pressure(pack, s, true, t)).transpose()?;
        let pr = rear_t.map(|t| brake_pressure(pack, s, false, t)).transpose()?;
        pack.edit(&format!("{s}.lsp"), |e| {
            if let Some(cg_y) = cg_y {
                if e.lsp.has_block(&["CAR_BODY"]) {
                    let [x, _, z] = e.vec3(&["CAR_BODY"], "vecCenterOfGravity")?;
                    e.set_ref(
                        &["CAR_BODY"],
                        "vecCenterOfGravity",
                        &format!("{} {} {}", n(x), n(cg_y), n(cg_z.unwrap_or(z))),
                    )?;
                }
            }
            if e.lsp.get(&["CAR_ROOT"], "CarId").is_ok() {
                e.set(&["CAR_ROOT"], "CarId", &car_id(&car.name).to_string())?;
            }
            for (i, (wheel, _, _, front)) in WHEELS.into_iter().enumerate() {
                let a = usize::from(!front);
                if let Some(hub_mass) = car.corners[i].unsprung_mass {
                    e.num(&[wheel], "InverseMass", 1.0 / hub_mass)?;
                }
                if let Some(pair) = &axles[a] {
                    let g = &pair[i % 2];
                    let p = [wheel];
                    e.set(&p, "vecPosOffset_NGP", "0 0 0")?;
                    e.set(&p, "vecDriveAxleJointPos_VF", &v3(g.drive_axle_joint_pos))?;
                    e.num(&p, "WishboneLength", g.wishbone_length)?;
                    e.set(&p, "vecJointMount_VF", &v3(g.joint_mount))?;
                    e.set(&p, "vecJointAxis_VF", &v3(g.joint_axis))?;
                    e.set(&p, "vecSteeringMount_VF", &v3(g.steering_mount))?;
                    e.set(&p, "vecStrutRodMount_SF", &v3(g.strut_rod_mount))?;
                    // The hub point carries the reference tyre's `HubOffset_NGP` (`Params::hub_offset`).
                    e.set_ref(&p, "vecStrutHubPoint_SF", &v3(g.strut_hub_point))?;
                    e.num(&p, "StrutDimX", g.strut_dim_x)?;
                    e.num(&p, "StrutDimZ", g.strut_dim_z)?;
                    e.set(&p, "WishboneSign", &format!("{:+}", g.wishbone_sign))?;
                    e.set(&p, "SteeringSign", &format!("{:+}", g.steering_sign))?;
                } else {
                    for key in ["vecDriveAxleJointPos_VF", "vecJointMount_VF", "vecSteeringMount_VF"] {
                        e.shift(&[wheel], key, [dx[i], if front { dy } else { 0.0 }])?;
                    }
                }
                let tyre = &car.tyres[a];
                let tyre_radius = tyre.radius.or(if front { car.tyre_radius } else { None });
                // The bump stop's rate (N/m) is the rubber's stiffness; NGP ramps it in over the rubber's gap.
                if let Some(rate) = car.corners[i].bump_stop_rate {
                    e.set_if(&[wheel, "SpringDamper"], "BumpRubberStiffness", rate)?;
                }
                if let Some(radius) = tyre_radius {
                    let old_r = e.get_f64(&[wheel, "Tyre"], "CarcassRadius_NGP")?;
                    let side = e.get_f64(&[wheel, "Tyre"], "SideWallHeight_NGP")?;
                    // The car's carcass radius where the core states it, else its outer radius less a tread.
                    let carcass = tyre.carcass_radius.unwrap_or(radius - 0.010);
                    e.num(&[wheel, "Tyre"], "CarcassRadius_NGP", carcass)?;
                    if let Some(tread) = tyre.tread_depth {
                        e.num(&[wheel, "Tyre"], "TreadDepth_NGP", tread)?;
                    }
                    // The reference's sidewall, grown by what the carcass radius grows.
                    e.num_ref(&[wheel, "Tyre"], "SideWallHeight_NGP", side + (carcass - old_r))?;
                }
                if let Some(width) = tyre.width {
                    e.num(&[wheel, "Tyre"], "CarcassWidth_NGP", width - 0.007)?;
                    e.num(&[wheel, "Tyre"], "TreadWidth_NGP", width - 0.025)?;
                }
                if let Some(tread_width) = tyre.tread_width {
                    e.num(&[wheel, "Tyre"], "TreadWidth_NGP", tread_width)?;
                }
                // Only where the reference states it (no RSF pack does): else NGP keeps its preset's.
                if let Some(stiffness) = tyre.vertical_stiffness {
                    e.set_if(&[wheel, "Tyre"], "CarcassStiffnessVertical_NGP", stiffness)?;
                }
            }
            Ok(())
        })?;

        // The solved rod lengths (a core with a static toe); else the baseline's, each surface's own.
        let kept_rods: [Option<f64>; 4] = {
            let setup = pack.lsp(&format!("setups/d_{s}.lsp"))?;
            std::array::from_fn(|i| {
                kept[i].and_then(|k| {
                    k.3.or_else(|| setup.get(&[WHEELS[i].1], "SteeringRodLength").ok()?.trim().parse().ok())
                })
            })
        };
        // The reference's final drive and drop gear slots, the setup's ids; the gears may push them up.
        let gear_layout = {
            let setup = pack.lsp(&format!("setups/d_{s}.lsp"))?;
            let id = |key: &str| setup.get(&["Drive"], key)?.trim().parse::<u32>().map_err(|e| format!("{key}: {e}"));
            gears::layout(gears, id("FinalDriveId")?, id("DropGearId")?)?
        };
        if s == "tarmac" {
            pack.report.notes.push(format!(
                "{gears} gears in rows 3 to {}; final drive in slot {}, drop gear in slot {}{}",
                gear_layout.rows,
                gear_layout.final_id,
                gear_layout.drop_id,
                if gear_layout.moved { " (moved up behind the gears)" } else { "" }
            ));
        }
        let final_drive = car.driveline.final_drive.ok_or("no final drive in the core")?;
        pack.edit(&format!("r_{s}.lsp"), |e| {
            if let Some(cg_y) = cg_y {
                let [x, _, z] = e.vec3(&["CarOptions"], "vecCenterOfGravity")?;
                e.set_ref(
                    &["CarOptions"],
                    "vecCenterOfGravity",
                    &format!("{} {} {}", n(x), n(cg_y), n(cg_z.unwrap_or(z))),
                )?;
            }
            e.num(&["CarOptions"], "InverseMass", inv_mass)?;
            if let Some(t) = steer_turns {
                e.num(&["CarOptions"], "MaxSteeringLockRangeMax", t + 0.001)?;
                e.num(&["CarOptions"], "MaxSteeringLockRangeMin", t - 0.001)?;
            }
            if let Some(curve) = &car.engine.torque {
                for k in 0..20 {
                    let rpm = k as f64 * 500.0;
                    let t = if rpm <= limiter { curve.at(rpm) } else { 0.0 };
                    e.num(&["CarOptions"], &format!("Tq{:02}", k * 5), t.round())?;
                }
            }
            // The pedal pressure's slider reaches 20 % over what the car's brakes need.
            for (key, need) in [("Front", pf), ("Rear", pr)] {
                if let Some(need) = need {
                    let max = e.get_f64(&["DriveOptions"], &format!("{key}BrakePressureMax"))?;
                    e.num_ref(&["DriveOptions"], &format!("{key}BrakePressureMax"), max.max(need * 1.2).round())?;
                }
            }
            for (i, option) in
                ["WheelOptionsLF", "WheelOptionsRF", "WheelOptionsLB", "WheelOptionsRB"].into_iter().enumerate()
            {
                if let Some(pair) = &axles[i / 2] {
                    let g = &pair[i % 2];
                    e.num(&[option], "nTopMountPositions", 0.0)?;
                    e.set(&[option], "vecTopMount00", &v3(g.top_mount))?;
                    e.num(&[option], "SteeringRodMin", g.steering_rod_length - 0.01)?;
                    e.num(&[option], "SteeringRodMax", g.steering_rod_length + 0.01)?;
                    e.num(&[option], "WheelAxisInclMin", g.wheel_axis_inclination - 0.15)?;
                    e.num(&[option], "WheelAxisInclMax", g.wheel_axis_inclination + 0.15)?;
                } else if let (Some((_, incl, _, _)), Some(rod)) = (kept[i], kept_rods[i]) {
                    // The physics holds the setup's values to these ranges.
                    e.num_ref(&[option], "SteeringRodMin", rod - 0.01)?;
                    e.num_ref(&[option], "SteeringRodMax", rod + 0.01)?;
                    e.num_ref(&[option], "WheelAxisInclMin", incl - 0.15)?;
                    e.num_ref(&[option], "WheelAxisInclMax", incl + 0.15)?;
                }
                if axles[i / 2].is_none() {
                    // A kept axle moved: its top mounts move with the joints.
                    for k in 0..8 {
                        let key = format!("vecTopMount{k:02}");
                        if e.vec3(&[option], &key).is_ok() {
                            e.shift(&[option], &key, [dx[i], if i < 2 { dy } else { 0.0 }])?;
                        }
                    }
                }
            }
            // The setup's anti-roll bars and bump stops must lie in their option ranges.
            for (axle_name, a) in [("Front", 0usize), ("Rear", 1)] {
                if let Some(rate) = car.axles[a].anti_roll_bar {
                    e.widen(&["CarOptions"], &format!("{axle_name}RollBarStiffness"), "", rate)?;
                }
                if let Some(rate) = car.corners[2 * a].bump_stop_rate.or_else(|| car.corners[2 * a + 1].bump_stop_rate)
                {
                    e.widen(&["DriveOptions"], "BumpStopStiffness", "_NGP", rate)?;
                }
            }
            // The setup's springs, dampers and ride heights, too: a default outside its range clamps on the page.
            for (i, (_, wheel, damper, _)) in WHEELS.into_iter().enumerate() {
                let option = damper.replacen("SpringDamper", "SpringDamperOptions", 1);
                let c = &car.corners[i];
                for (prefix, value) in [
                    ("SpringStiffness", c.spring_rate),
                    ("DampBump", c.bump_damping),
                    ("DampRebound", c.rebound_damping),
                ] {
                    if let Some(value) = value {
                        e.widen(&[&option], prefix, "", value)?;
                    }
                }
                if let Some(pair) = &axles[i / 2] {
                    let option = wheel.replacen("Wheel", "WheelOptions", 1);
                    e.widen(&[&option], "PlatformHeight", "", pair[i % 2].strut_platform_height)?;
                }
                if let Some(pressure) = c.tyre_pressure {
                    let option = damper.replacen("SpringDamper", "TyreOptions", 1);
                    e.widen(&[&option], "Pressure", "", pressure)?;
                }
            }
            // The table's peak is the car's, NGP's `MaxTorque_NGP` carries the reference's ratio to it.
            e.num_ref(&["EngineOptions"], "MaxTorque_NGP", (peak * torque_scale).round())?;
            if let Some(idle) = car.engine.idle_rpm {
                e.num(&["EngineOptions"], "IdleRPM_NGP", idle)?;
            }
            if let Some(brake) = car.engine.brake_coefficient {
                e.num(&["EngineOptions"], "BrakeCoefficient_NGP", brake * 100.0)?;
            }
            let ratios: Vec<f64> = std::iter::once(car.driveline.reverse_ratio.unwrap_or(0.0))
                .chain(car.driveline.gear_ratios.iter().copied())
                .collect();
            write_gear_rows(e, &ratios, final_drive, &gear_layout)?;
            // The fixed front share, on an AWD car that states one, as a type 7 split. A car whose source
            // states none keeps the reference's type.
            let rear_split = (layout == Layout::Awd).then_some(car.driveline.rear_torque_split).flatten();
            write_torque_split(e, rear_split)?;
            Ok(())
        })?;

        pack.edit(&format!("setups/d_{s}.lsp"), |e| {
            write_gear_ids(e, &gear_layout)?;
            if let Some(t) = steer_turns {
                e.num(&["Car"], "MaxSteeringLock", t)?;
            }
            // Differentials: an axle's lock under power and coast is `<Axle>DiffThrottle_00` and `Brake_00` (the other
            // knots are 0); the centre diff is an 11-knot map in the throttle and in the brake, which keeps its shape
            // and takes the core's lock as its top.
            let diffs = &car.driveline.diffs;
            let (front_d, rear_d, centre_d) = match layout {
                Layout::Fwd => (Some(&diffs.front), None, None),
                Layout::Rwd => (None, Some(&diffs.rear), None),
                Layout::Awd => (Some(&diffs.front), Some(&diffs.rear), Some(&diffs.centre)),
            };
            for (axle_name, d) in [("Front", front_d), ("Rear", rear_d)] {
                if let Some(d) = d {
                    if let Some(v) = d.lock_power {
                        e.num(&["VehicleControlUnit"], &format!("{axle_name}DiffThrottle_00"), v)?;
                    }
                    if let Some(v) = d.lock_coast {
                        e.num(&["VehicleControlUnit"], &format!("{axle_name}DiffBrake_00"), v)?;
                    }
                }
            }
            if let Some(d) = centre_d {
                for (prefix, lock) in [("CenterDiffThrottle", d.lock_power), ("CenterDiffBrake", d.lock_coast)] {
                    let Some(lock) = lock else { continue };
                    let top = (0..=10)
                        .filter_map(|k| e.get_f64(&["VehicleControlUnit"], &format!("{prefix}_{k:02}")).ok())
                        .fold(0.0, f64::max);
                    if top > 0.0 {
                        for k in 0..=10 {
                            let v = e.get_f64(&["VehicleControlUnit"], &format!("{prefix}_{k:02}"))?;
                            e.num_ref(
                                &["VehicleControlUnit"],
                                &format!("{prefix}_{k:02}"),
                                (v / top * lock).clamp(0.0, 1.0),
                            )?;
                        }
                    } else {
                        // The reference's centre diff has no lock to scale (most peers' centre diff is a fixed
                        // 50:50 or a map the median zeroed): the lock goes in the first knot, which the types
                        // that read one value (locked, biasing, viscous) take. Left at 0 the diff is open and
                        // the slipping axle takes the torque.
                        e.num(&["VehicleControlUnit"], &format!("{prefix}_00"), lock)?;
                    }
                }
            }
            write_dynamics(e, car, s)?;
            // The pedal pressure that makes the core's torque with the reference's pad friction and piston area.
            if let Some(pf) = pf {
                e.num_ref(&["Drive"], "MaxBrakePressureFront", pf.round())?;
            }
            if let Some(pr) = pr {
                e.num_ref(&["Drive"], "MaxBrakePressureRear", pr.round())?;
            }
            for (i, (_, setup, damper, front)) in WHEELS.into_iter().enumerate() {
                let a = usize::from(!front);
                let spring = match car.corners[i].spring_rate {
                    Some(rate) => rate,
                    None => e.get_f64(&[damper], "SpringStiffness")?,
                };
                if let Some(pair) = &axles[a] {
                    let g = &pair[i % 2];
                    let share = if front { front_weight } else { 1.0 - front_weight };
                    // The strut carries the load's part along its slide axis (`strut_rates`).
                    let force = mass * 9.81 * share / 2.0 * pose(g, g.static_travel, 0.0).knuckle[2][2];
                    // The spring's free length uses the reference's helper spring.
                    let helper_min = e.get_f64(&[damper], "HelperSpringMinLength")?;
                    e.num_ref(
                        &[damper],
                        "SpringLength",
                        spring_free_length(force, spring, g.static_travel, helper_min),
                    )?;
                    e.set(&[setup], "TopMountSlot", "0")?;
                    e.num(&[setup], "SteeringRodLength", g.steering_rod_length)?;
                    e.num(&[setup], "StrutPlatformHeight", g.strut_platform_height)?;
                    e.num(&[setup], "WheelAxisInclination", g.wheel_axis_inclination)?;
                } else if kept[i].is_none() {
                    continue;
                } else if let Some((travel, incl, dz, rod)) = kept[i] {
                    let share = if front { front_weight } else { 1.0 - front_weight };
                    let force = mass * 9.81 * share / 2.0 / -dz;
                    let helper_min = e.get_f64(&[damper], "HelperSpringMinLength")?;
                    // An axle kept from the reference: its linkage, so its inclination and spring length are NGP-only.
                    e.num_ref(&[damper], "SpringLength", spring_free_length(force, spring, travel, helper_min))?;
                    e.num_ref(&[setup], "WheelAxisInclination", incl)?;
                    if let Some(rod) = rod {
                        e.num_ref(&[setup], "SteeringRodLength", rod)?;
                    }
                }
                e.num(&[damper], "SpringStiffness", spring)?;
                // The running pressure the core states (Pa, the setup's own value as NGP reads it).
                if let Some(p) = car.corners[i].tyre_pressure {
                    e.num(&[&damper.replacen("SpringDamper", "Tyre", 1)], "Pressure", p)?;
                }
                if let Some(d) = car.corners[i].bump_damping {
                    e.num(&[damper], "DampingBump", d)?;
                }
                if let Some(d) = car.corners[i].rebound_damping {
                    e.num(&[damper], "DampingRebound", d)?;
                }
            }
            Ok(())
        })?;
    }

    for (name, a) in [("front", 0usize), ("rear", 1)] {
        if car.axles[a].anti_roll_bar.is_none() {
            pack.report.notes.push(format!(
                "no [ARB] {} in suspensions.ini: the {name} roll bar stays the baseline's",
                name.to_uppercase()
            ));
        }
    }
    if car.aero.downforce.is_none() {
        pack.report.notes.push("no aero.ini: the baseline's downforce stays".into());
    }
    if layout == Layout::Awd
        && car.driveline.diffs.centre.lock_power.is_none()
        && car.driveline.diffs.centre.lock_coast.is_none()
    {
        pack.report.notes.push(
            "no [AWD] centre diff in drivetrain.ini (only [DIFFERENTIAL] or [AWD2]): the nearest peer's centre diff stays".into(),
        );
    }
    pack.report.notes.push("kept from the reference: thermal and wear data, bump stop travels and damping, clutch and shift times, engine braking, brake pads and calipers, tyre grip, lights, body parts".into());
    Ok(())
}

/// `setups/d_<surface>.lsp`: the anti-roll bars (the core's N/m is NGP's unit: the force on the bar per metre of the two
/// sides' travel difference), the bump stops' rate (N/m) and the fast damping. NGP's high-speed damping takes over from the
/// slow above its break speed (m/s), as AC's does above `DAMP_FAST_*THRESHOLD`. Keys a pack does not have (the bump stop
/// and high-speed rebound keys are NGP 7's) are not added.
fn write_dynamics(e: &mut Edit, car: &Car, _surface: &str) -> Result<(), String> {
    for (axle_name, a) in [("Front", 0usize), ("Rear", 1)] {
        if let Some(rate) = car.axles[a].anti_roll_bar {
            e.num(&["Car"], &format!("{axle_name}RollBarStiffness"), rate)?;
        }
        if let Some(rate) = car.corners[2 * a].bump_stop_rate.or_else(|| car.corners[2 * a + 1].bump_stop_rate) {
            e.set_if(&["Drive"], &format!("BumpStopStiffness{axle_name}_NGP"), rate)?;
        }
        if let Some(rate) = car.corners[2 * a].fast_rebound_damping {
            e.set_if(&["Drive"], &format!("HighSpeedDampingRebound{axle_name}_NGP"), rate)?;
        }
        if let Some(threshold) = car.corners[2 * a].fast_rebound_threshold {
            e.set_if(&["Drive"], &format!("HighSpeedBreakRebound{axle_name}_NGP"), threshold)?;
        }
    }
    for (i, (_, _, damper, _)) in WHEELS.into_iter().enumerate() {
        if let Some(rate) = car.corners[i].fast_bump_damping {
            e.set_if(&[damper], "DampingBumpHighSpeed", rate)?;
        }
        if let Some(threshold) = car.corners[i].fast_bump_threshold {
            e.set_if(&[damper], "BumpHighSpeedBreak", threshold)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod adapter_tests {
    use super::*;

    /// Text of the three files' gear parts as a pack with `donor_gears` gears holds them (slots 0 to 12; the final drive
    /// in slot 9 at 25/25, the drop gear's slots 10 to 12; ids as the packs' `1..=rows`).
    fn synthetic(donor_gears: usize, drop_id: u32) -> [Edit; 3] {
        let rows = donor_gears + 2;
        let mut r = String::from("((\"x\"\n DriveOptions\n (\"(null)\"\n  Gears\t\t\t");
        r += &format!("{rows}\n");
        for k in 0..13 {
            let (p, g) = if k == 9 {
                (25, 25)
            } else if k >= 10 {
                (50 + k, 12)
            } else {
                (0, 0)
            };
            r += &format!("  GearList{k:02}Pinion {p}\n  GearList{k:02}Gear {g}\n  GearList{k:02}TorqueMax 10000.0\n  GearList{k:02}TorqueMin -8000.0\n");
        }
        r += "  FinalDriveOptionsMin 9\n  FinalDriveOptionsMax 9\n  DropGearOptionsMin 10\n  DropGearOptionsMax 12\n ))\n";
        let mut d = String::from("((\"CarSetup\"\n Drive\n (\":-D\"\n");
        for k in 0..8 {
            d += &format!("  GearId{k}\t{}\n", k + 1);
        }
        d += &format!("  FinalDriveId\t9\n  DropGearId\t{drop_id}\n ))\n");
        let mut c =
            String::from("((\"PhysicsEngine\"\n CAR_ROOT\n (\"CAR_ROOT\"\n Drive\n (\"Drive\"\n  NumberOfGears\t");
        c += &format!("{rows}\n )\n ControlUnit\n (\"ControlUnit\"\n  RPMLimit 7000.0\n");
        let (up, down) = (
            [0.0, 0.0, 6980.0, 6870.0, 6670.0, 6520.0, 6400.0, 6300.0],
            [0.0, 0.0, 0.0, 4400.0, 4700.0, 5110.0, 5420.0, 5500.0],
        );
        for g in 0..8 {
            let (u, d) = (
                if (2..rows - 1).contains(&g) { up[g] } else { 0.0 },
                if (3..rows).contains(&g) { down[g] } else { 0.0 },
            );
            c += &format!("  Gear{g}Upshift {u:.1}\n  Gear{g}Downshift {d:.1}\n");
        }
        c += " ))\n))\n";
        let edit = |file: &str, t: String| Edit::new(Lsp::new(t), file);
        [edit("r", r), edit("d", d), edit("c", c)]
    }

    #[test]
    fn gear_rows_fit_four_to_eight_gears() {
        for gears in 4..=8usize {
            let [mut r, mut d, mut c] = synthetic(5, 11);
            let ratios: Vec<f64> = std::iter::once(-3.3).chain((0..gears).map(|i| 3.6 - 0.4 * i as f64)).collect();
            let layout = gears::layout(gears, 9, 11).unwrap();
            write_gear_rows(&mut r, &ratios, 4.1, &layout).unwrap();
            write_gear_ids(&mut d, &layout).unwrap();
            write_shift_tables(&mut c, gears, 1.0).unwrap();
            let get = |e: &Edit, path: &[&str], k: &str| e.get_f64(path, k).unwrap();
            let o = ["DriveOptions"];
            assert_eq!(get(&r, &o, "Gears"), (gears + 2) as f64);
            assert_eq!(get(&c, &["CAR_ROOT", "Drive"], "NumberOfGears"), (gears + 2) as f64);
            // Each setup row names the slot that holds its ratio, the gears from slot 3, the last one the top gear's.
            let slot = |e: &Edit, k: usize| get(e, &["Drive"], &format!("GearId{k}")) as usize;
            let ratio = |slot: usize| {
                get(&r, &o, &format!("GearList{slot:02}Gear")) / get(&r, &o, &format!("GearList{slot:02}Pinion"))
            };
            for i in 0..gears {
                assert_eq!(slot(&d, i + 2), i + 3, "{gears} gears, gear {}", i + 1);
                assert!((ratio(i + 3) / ratios[i + 1] - 1.0).abs() < 0.02);
            }
            assert_eq!(slot(&d, gears + 1), gears + 2);
            // The final drive in series with the drop gear is AC's, whichever slots they sit in.
            let (f, p) = (get(&d, &["Drive"], "FinalDriveId") as usize, get(&d, &["Drive"], "DropGearId") as usize);
            assert!(f > gears + 2 && p > gears + 2 && f != p, "{gears} gears: final {f}, drop {p}");
            let total = ratio(f) / ratio(p);
            assert!((total / 4.1 - 1.0).abs() < 0.02, "{gears} gears: {total}");
            assert!(
                get(&r, &o, "FinalDriveOptionsMin") as usize <= f && f <= get(&r, &o, "FinalDriveOptionsMax") as usize
            );
            assert!(get(&r, &o, "DropGearOptionsMin") as usize <= p && p <= get(&r, &o, "DropGearOptionsMax") as usize);
            // The shift tables: the top gear does not shift up, the first not down, none past the top.
            let unit = ["CAR_ROOT", "ControlUnit"];
            let (top, key) = (gears + 1, |g: usize, w: &str| format!("Gear{g}{w}"));
            assert_eq!(c.get_f64(&unit, &key(top, "Upshift")).unwrap_or(0.0), 0.0);
            assert!(get(&c, &unit, &key(top, "Downshift")) > 0.0 && get(&c, &unit, &key(2, "Upshift")) > 0.0);
            assert_eq!(c.get_f64(&unit, &key(2, "Downshift")).unwrap_or(0.0), 0.0);
            assert_eq!(c.get_f64(&unit, &key(top + 1, "Downshift")).unwrap_or(0.0), 0.0);
        }
    }

    #[test]
    fn reverse_is_a_negative_row_from_the_core_s_magnitude() {
        let [mut r, ..] = synthetic(5, 11);
        let layout = gears::layout(5, 9, 11).unwrap();
        // The core holds reverse's magnitude (`driveline.reverse_ratio`): NGP's row must still drive backwards.
        write_gear_rows(&mut r, &[3.3, 3.6, 2.5, 1.8, 1.3, 1.0], 4.1, &layout).unwrap();
        let o = ["DriveOptions"];
        let (pinion, gear) = (r.get_f64(&o, "GearList01Pinion").unwrap(), r.get_f64(&o, "GearList01Gear").unwrap());
        assert!(gear < 0.0 && ((gear / pinion).abs() / 3.3 - 1.0).abs() < 0.02, "reverse row {gear} / {pinion}");
        assert!(r.get_f64(&o, "GearList03Gear").unwrap() > 0.0, "first gear stays positive");
    }

    #[test]
    fn a_drop_gear_in_slot_ten_is_written_there() {
        let [mut r, mut d, _] = synthetic(5, 10);
        let layout = gears::layout(5, 9, 10).unwrap();
        write_gear_rows(&mut r, &[-3.0, 3.5, 2.5, 1.8, 1.3, 1.0], 4.0, &layout).unwrap();
        write_gear_ids(&mut d, &layout).unwrap();
        let o = ["DriveOptions"];
        let ratio = |s: u32| {
            r.get_f64(&o, &format!("GearList{s}Pinion")).unwrap() / r.get_f64(&o, &format!("GearList{s}Gear")).unwrap()
        };
        assert!((ratio(10) - 4.0).abs() < 0.1, "{}", ratio(10));
        assert_eq!(d.get_f64(&["Drive"], "DropGearId").unwrap(), 10.0);
    }

    #[test]
    fn a_rear_split_becomes_a_type_7_torque_split() {
        // A type 6 pack (0x4436: centre locked, front and rear torque-biasing) with no TorqueSplit key.
        let mut e = Edit::new(
            Lsp::new("((\"x\"\n DriveOptions\n (\"(null)\"\n  Features_NGP 17462\n  Gears 7\n ))\n".into()),
            "r",
        );
        // No stated split: the reference's type and (absent) split stay.
        write_torque_split(&mut e, None).unwrap();
        assert_eq!(e.get_f64(&["DriveOptions"], "Features_NGP").unwrap(), 17462.0);
        assert!(e.lsp.get(&["DriveOptions"], "TorqueSplit_NGP").is_err());
        // A rear share of 65 (35 to the front) is type 7 with a 65 split: the diff nibbles kept, the key added.
        write_torque_split(&mut e, Some(0.65)).unwrap();
        let features = e.get_f64(&["DriveOptions"], "Features_NGP").unwrap() as u32;
        assert_eq!((features & 0xF, features & !0xF), (7, 17462 & !0xF));
        assert_eq!(e.get_f64(&["DriveOptions"], "TorqueSplit_NGP").unwrap(), 65.0);
        assert!(e.lsp.text.find("TorqueSplit_NGP").unwrap() < e.lsp.text.find("Gears").unwrap());
        // A 50 split is still type 7 with a 50 split (the type6 50:50 factor, written down).
        write_torque_split(&mut e, Some(0.5)).unwrap();
        assert_eq!(e.get_f64(&["DriveOptions"], "TorqueSplit_NGP").unwrap(), 50.0);
        // Out-of-range shares clamp to the axles.
        write_torque_split(&mut e, Some(1.4)).unwrap();
        assert_eq!(e.get_f64(&["DriveOptions"], "TorqueSplit_NGP").unwrap(), 100.0);
    }

    #[test]
    fn a_missing_downforce_key_is_added_not_dropped() {
        // The E30's peer: a rear key, no front key. The front force must land, not vanish.
        let mut e = Edit::new(
            Lsp::new("((\"CAR_ROOT\"\n FrontArea\t1.9\n DragCoefficient\t0.4\n RearDownforce_NGP\t250\n))\n".into()),
            "common",
        );
        write_downforce(&mut e, 169.2, 189.0).unwrap();
        assert_eq!(e.get_f64(&["CAR_ROOT"], "FrontDownforce_NGP").unwrap(), 169.0);
        assert_eq!(e.get_f64(&["CAR_ROOT"], "RearDownforce_NGP").unwrap(), 189.0);
        // Both missing: added after DragCoefficient.
        let mut e =
            Edit::new(Lsp::new("((\"CAR_ROOT\"\n DragCoefficient\t0.4\n InverseMass\t0.001\n))\n".into()), "common");
        write_downforce(&mut e, 100.0, 200.0).unwrap();
        assert_eq!(e.get_f64(&["CAR_ROOT"], "FrontDownforce_NGP").unwrap(), 100.0);
        assert_eq!(e.get_f64(&["CAR_ROOT"], "RearDownforce_NGP").unwrap(), 200.0);
        assert!(e.lsp.text.find("FrontDownforce_NGP").unwrap() < e.lsp.text.find("InverseMass").unwrap());
    }

    #[test]
    fn a_disc_maps_to_ngps_brake_keys() {
        // An outer radius of 0.16 m: the pad acts at 0.81 of it; the plate area is 0.857 of the ring's two faces.
        let (effective, plate) = brake_disc_keys(0.16);
        assert!((effective - 0.1296).abs() < 1e-9);
        let faces = 2.0 * std::f64::consts::PI * (0.16f64.powi(2) - (0.62f64 * 0.16).powi(2));
        assert!((plate - 0.857 * faces).abs() < 1e-9);
        assert!((ENGINE_THERMAL_SHARE - 20.0 / 70.0).abs() < 1e-12);
    }

    #[test]
    fn inertia_goes_to_ngps_axes_inverted() {
        // The spec's [roll, pitch, yaw] is NGP's [pitch, roll, yaw] inverse.
        assert_eq!(inverse_inertia([400.0, 1000.0, 2000.0]), [1.0 / 1000.0, 1.0 / 400.0, 1.0 / 2000.0]);
    }

    #[test]
    fn dynamics_map_roll_bars_bump_stops_and_fast_damping() {
        let layer = |v: f64| Some(v);
        let mut car = Car::new("t");
        car.axles[0].anti_roll_bar = layer(12000.0);
        car.corners[0].bump_stop_rate = layer(250000.0);
        car.corners[0].fast_rebound_damping = layer(4000.0);
        car.corners[0].fast_rebound_threshold = layer(0.06);
        car.corners[2].bump_stop_rate = layer(250000.0);
        for w in 0..2 {
            car.corners[w].fast_bump_damping = layer(2200.0);
            car.corners[w].fast_bump_threshold = layer(0.05);
        }
        let mut text = String::from("((\"S\"\n Car\n (\"Car\"\n  FrontRollBarStiffness 15000\n  RearRollBarStiffness 15500\n )\n Drive\n (\":-D\"\n  BumpStopStiffnessFront_NGP 168000\n  BumpStopStiffnessRear_NGP 172500\n  HighSpeedBreakReboundFront_NGP 0.3\n  HighSpeedDampingReboundFront_NGP 4960\n )\n");
        for d in ["SpringDamperLF", "SpringDamperRF", "SpringDamperLB", "SpringDamperRB"] {
            text += &format!(" {d}\n (\":-D\"\n  BumpHighSpeedBreak 0.3\n  DampingBumpHighSpeed 4130\n )\n");
        }
        text += "))\n";
        let mut e = Edit::new(Lsp::new(text), "d");
        write_dynamics(&mut e, &car, "tarmac").unwrap();
        let get = |e: &Edit, p: &[&str], k: &str| e.get_f64(p, k).unwrap();
        assert_eq!(get(&e, &["Car"], "FrontRollBarStiffness"), 12000.0);
        assert_eq!(
            get(&e, &["Car"], "RearRollBarStiffness"),
            15500.0,
            "no roll bar in the core: the reference's stays"
        );
        assert_eq!(get(&e, &["Drive"], "BumpStopStiffnessFront_NGP"), 250000.0);
        assert_eq!(get(&e, &["Drive"], "HighSpeedDampingReboundFront_NGP"), 4000.0);
        assert_eq!(get(&e, &["Drive"], "HighSpeedBreakReboundFront_NGP"), 0.06);
        assert_eq!(get(&e, &["SpringDamperRF"], "DampingBumpHighSpeed"), 2200.0);
        assert_eq!(get(&e, &["SpringDamperRF"], "BumpHighSpeedBreak"), 0.05);
        assert_eq!(get(&e, &["SpringDamperLB"], "DampingBumpHighSpeed"), 4130.0);
        // A key the pack lacks is not added.
        assert!(e.lsp.get(&["Drive"], "HighSpeedDampingReboundRear_NGP").is_err());
    }

    #[test]
    fn a_car_with_a_namespace_is_refused() {
        let mut car = Car::new("t");
        car.namespaces.insert(crate::NAMESPACE.into(), rbr_car_spec::car::Namespace::default());
        assert!(fill_ngp(&mut car, &[]).unwrap_err().contains("already has an ngp namespace"));
    }
}

#[cfg(test)]
mod rate_tests {
    use super::*;
    use rbr_car_spec::parts::SuspensionKind;

    fn car(ratio: Option<f64>) -> Car {
        let mut car = Car::new("t");
        for w in 0..4 {
            car.suspension[w].motion_ratio_at_init = ratio;
            car.corners[w].spring_rate = Some(90000.0);
            car.corners[w].bump_damping = Some(8000.0);
            car.corners[w].bump_stop_rate = Some(80000.0);
        }
        car.axles[0].anti_roll_bar = Some(17000.0);
        car
    }

    /// The core's rates are the element's: the fill's source states them at the wheel, `k / MR^2`, so NGP's strut at its
    /// own ratio gives the same wheel rate.
    #[test]
    fn a_sources_element_rates_go_to_the_fill_at_the_wheel() {
        let c = at_the_wheel(car(Some(1.2)));
        assert!((c.corners[0].spring_rate.unwrap() - 90000.0 / 1.44).abs() < 1e-9);
        assert!((c.corners[3].bump_damping.unwrap() - 8000.0 / 1.44).abs() < 1e-9);
        assert!((c.corners[1].bump_stop_rate.unwrap() - 80000.0 / 1.44).abs() < 1e-9);
        assert!((c.axles[0].anti_roll_bar.unwrap() - 17000.0 / 1.44).abs() < 1e-9);
        assert_eq!(c.axles[1].anti_roll_bar, None);
    }

    /// A ratio of 1 (an AC car's rates are at the wheel) or none stated leaves the rates as they are.
    #[test]
    fn a_unit_or_missing_ratio_changes_nothing() {
        for ratio in [Some(1.0), None] {
            assert_eq!(at_the_wheel(car(ratio)), car(ratio));
        }
    }

    /// The beam is the roll bar NGP's pack has: `K_t / track^2 x MR^2`, over a separate bar's rate; the core keeps the two apart.
    #[test]
    fn a_twist_beam_axle_is_ngps_roll_bar_in_the_export() {
        let mut c = car(Some(1.18));
        c.axle_geometry[1].kind = Some(SuspensionKind::TwistBeam);
        c.axle_geometry[1].beam_torsional_stiffness = Some(20000.0);
        c.axle_geometry[1].track = Some(1.422);
        let bar = 20000.0 / (1.422 * 1.422) * 1.18 * 1.18;
        let with = crate::beam_as_bar(&c);
        assert!((with.axles[1].anti_roll_bar.unwrap() - bar).abs() < 1e-6);
        assert_eq!(with.axles[0].anti_roll_bar, Some(17000.0), "the front keeps its bar");
        assert_eq!(c.axles[1].anti_roll_bar, None, "the core is not changed");
        c.axles[1].anti_roll_bar = Some(5000.0);
        assert!((crate::beam_as_bar(&c).axles[1].anti_roll_bar.unwrap() - bar - 5000.0).abs() < 1e-6);
    }
}
