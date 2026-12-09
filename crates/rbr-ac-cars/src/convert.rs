//! An AC car onto an NGP physics pack, by donor: the pack of a hand-made NGP car of the same drive layout is copied and
//! the values AC defines directly are overwritten; everything AC has no counterpart for (thermal and wear data, the
//! diff maps, the hinge geometry, the hinged body parts, brake pressures, the roll bars) stays the donor's. Every
//! change is listed in the [`Report`], old value and new.
use crate::car::{AcCar, Axle, Diff, Drive};
use crate::gears;
use crate::geometry::{axle_geometry, from_pack, pose, spring_free_length, steering_gain, Params, WheelGeometry, V3};
use crate::lsp_patch::Lsp;
use crate::provenance::{self, Provenance, Writes};
use std::collections::BTreeMap;
use std::path::Path;

/// The surfaces every pack has: files `<s>.lsp`, `r_<s>.lsp`, `setups/d_<s>.lsp`.
const SURFACES: [&str; 3] = ["tarmac", "gravel", "snow"];
const WHEELS: [(&str, &str, &str, bool); 4] = [
    ("CAR_WHEEL_LF", "WheelLF", "SpringDamperLF", true),
    ("CAR_WHEEL_RF", "WheelRF", "SpringDamperRF", true),
    ("CAR_WHEEL_LB", "WheelLB", "SpringDamperLB", false),
    ("CAR_WHEEL_RB", "WheelRB", "SpringDamperRB", false),
];
/// NGP's torque table has 16 knots.
const KNOTS: usize = 16;

fn n(x: f64) -> String {
    let s = format!("{x:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The inverse inertia diagonal in NGP's axes (x lateral, y forward, z up: pitch, roll, yaw) of a box `[w, h, l]`
/// of mass `m`: `I = m/12 (a² + b²)`. Checked against the NGP Fiesta R2 and the AC mod of the same car: pitch and yaw
/// within 3 %, roll 34 % under (the box has no low centre of mass).
pub fn inverse_inertia(mass: f64, [w, h, l]: [f64; 3]) -> [f64; 3] {
    let i = |a: f64, b: f64| mass / 12.0 * (a * a + b * b);
    [1.0 / i(h, l), 1.0 / i(w, h), 1.0 / i(w, l)]
}

/// The 16 `(rpm, shape)` knots of NGP's torque table and the peak torque the shape is relative to: 14 knots from 0 to
/// the limiter, then the cut (0) just above it and far above it.
pub fn torque_table(car: &AcCar) -> ([f64; KNOTS], [f64; KNOTS], f64) {
    let (peak, _) = car.peak_torque();
    let mut rpm = [0.0; KNOTS];
    let mut shape = [0.0; KNOTS];
    for i in 0..14 {
        rpm[i] = (car.limiter * i as f64 / 13.0).round();
        shape[i] = car.wot_torque(rpm[i]) / peak;
    }
    rpm[14] = car.limiter + 250.0;
    rpm[15] = car.limiter + 2375.0;
    (rpm, shape, peak)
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

#[derive(Default)]
pub struct Report {
    /// `(file, what, old, new)`.
    pub changes: Vec<(String, String, String, String)>,
    pub notes: Vec<String>,
    /// Every key of the pack and where its value came from (a pack with no donor only).
    pub provenance: Vec<Provenance>,
}

struct Pack {
    files: BTreeMap<String, Vec<u8>>,
    report: Report,
    /// The keys `apply` wrote, for the provenance.
    writes: Writes,
}

impl Pack {
    fn read(dir: &Path) -> Result<Pack, String> {
        fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
            for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, base, out)?;
                } else {
                    let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                    out.insert(rel, std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?);
                }
            }
            Ok(())
        }
        let mut files = BTreeMap::new();
        walk(dir, dir, &mut files)?;
        Ok(Pack { files, report: Report::default(), writes: Vec::new() })
    }

    fn lsp(&self, file: &str) -> Result<Lsp, String> {
        let b = self.files.get(file).ok_or_else(|| format!("the donor has no {file}"))?;
        Ok(Lsp::new(String::from_utf8_lossy(b).into_owned()))
    }

    fn write(&self, out: &Path) -> Result<(), String> {
        for (name, bytes) in &self.files {
            let path = out.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("{}: {e}", path.display()))?;
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(())
    }

    /// Reads `file`, applies `edit`, stores it back.
    fn edit(&mut self, file: &str, edit: impl FnOnce(&mut Edit) -> Result<(), String>) -> Result<(), String> {
        let mut e = Edit { lsp: self.lsp(file)?, file: file.to_owned(), changes: Vec::new(), writes: Vec::new() };
        edit(&mut e).map_err(|m| format!("{file}: {m}"))?;
        self.files.insert(file.to_owned(), e.lsp.text.into_bytes());
        self.report.changes.extend(e.changes);
        self.writes.extend(e.writes);
        Ok(())
    }
}

struct Edit {
    lsp: Lsp,
    file: String,
    changes: Vec<(String, String, String, String)>,
    /// `(file, path, key)` of every key written.
    writes: Writes,
}

impl Edit {
    fn wrote(&mut self, path: &[&str], key: &str) {
        self.writes.push((self.file.clone(), path.iter().map(|p| (*p).to_owned()).collect(), key.to_owned()));
    }

    fn set(&mut self, path: &[&str], key: &str, value: &str) -> Result<(), String> {
        let old = self.lsp.get(path, key)?;
        self.wrote(path, key);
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

    /// `set`, or the key added after `after` when the file has none (the optional keys NGP reads when present).
    fn set_or_add(&mut self, path: &[&str], key: &str, value: &str, after: &str) -> Result<(), String> {
        if self.lsp.get(path, key).is_ok() {
            return self.set(path, key, value);
        }
        self.changes.push((self.file.clone(), format!("{}/{key}", path.join("/")), "(none)".into(), value.to_owned()));
        self.wrote(path, key);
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
                self.num(path, &min, value)?;
            }
            if value > hi {
                self.num(path, &max, value)?;
            }
        }
        Ok(())
    }

    /// Moves a vector's y by `dy`.
    fn shift_y(&mut self, path: &[&str], key: &str, dy: f64) -> Result<(), String> {
        let [x, y, z] = self.vec3(path, key)?;
        self.set(path, key, &format!("{} {} {}", n(x), n(y + dy), n(z)))
    }
}

fn v3(a: V3) -> String {
    a.map(n).join(" ")
}

fn nibble(features: f64) -> u32 {
    features as u32 & 0xF
}

/// The common file's `NumberOfGears` and the shift tables for `gears` gears (`gears::shift_rows` on the baseline's),
/// scaled by `scale` (the new limiter over the baseline's). Rows 8 and 9 are keys NGP reads when present: added, as a
/// pair, after the row before. A zero row the baseline has stays as it is.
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
        if g >= 8 || u != 0.0 || old_up[g] != 0.0 {
            e.set_or_add(&unit, &format!("Gear{g}Upshift"), &n(u), &after)?;
        }
        if g >= 8 || d != 0.0 || old_down[g] != 0.0 {
            // After the row's upshift, which a baseline whose peers have no upshift there (a top gear) lacks.
            let upshift = format!("Gear{g}Upshift");
            let after = if e.lsp.get(&unit, &upshift).is_ok() { upshift } else { after };
            e.set_or_add(&unit, &format!("Gear{g}Downshift"), &n(d), &after)?;
        }
    }
    Ok(())
}

/// `r_<surface>.lsp`: the gear rows (`ratios`: reverse, then the gears), the final drive and the drop gear in the slots of `layout`.
fn write_gear_rows(e: &mut Edit, ratios: &[f64], final_drive: f64, layout: &gears::Layout) -> Result<(), String> {
    e.num(&["DriveOptions"], "Gears", layout.rows as f64)?;
    for (i, ratio) in ratios.iter().copied().enumerate() {
        // Slot 1 reverse, slot 2 neutral, slots 3.. the gears.
        let slot = if i == 0 { 1 } else { i + 2 };
        let (p, g) = teeth(ratio);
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
    e.set(&["DriveOptions"], &format!("GearList{ds:02}Pinion"), &g.to_string())?;
    e.set(&["DriveOptions"], &format!("GearList{ds:02}Gear"), &p.to_string())?;
    Ok(())
}

/// `setups/d_<surface>.lsp`: the row each setup gear takes, the final drive's and the drop gear's.
fn write_gear_ids(e: &mut Edit, layout: &gears::Layout) -> Result<(), String> {
    let drive = ["Drive"];
    for (k, id) in layout.ids.iter().enumerate() {
        let after = format!("GearId{}", k.saturating_sub(1));
        e.set_or_add(&drive, &format!("GearId{k}"), &id.to_string(), &after)?;
    }
    e.num(&drive, "FinalDriveId", layout.final_id as f64)?;
    e.num(&drive, "DropGearId", layout.drop_id as f64)?;
    Ok(())
}

/// Converts `car` onto a copy of the donor pack at `donor`, written to `out`.
pub fn convert(car: &AcCar, donor: &Path, out: &Path) -> Result<Report, String> {
    let mut pack = Pack::read(donor)?;
    apply(car, &mut pack, false)?;
    pack.write(out)?;
    Ok(pack.report)
}

/// Converts `car` onto a baseline made from the installed NGP cars nearest it (`synth`): no donor.
pub fn convert_synth(car: &AcCar, corpus: &[crate::corpus::Peer], out: &Path) -> Result<Report, String> {
    let peers = crate::synth::nearest(corpus, car, crate::synth::NEAREST)?;
    let base = crate::synth::baseline_with_sources(corpus, car)?;
    let mut pack = Pack { files: base.files, report: Report::default(), writes: Vec::new() };
    pack.report.notes.push(format!(
        "baseline from the median of: {}",
        peers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
    ));
    apply(car, &mut pack, true)?;
    pack.report.provenance = provenance::classify(&pack.files, &base.sources, &pack.writes)?;
    pack.write(out)?;
    Ok(pack.report)
}

/// FNV-1a of the folder name: the pack's `CarId` (the original anti-tamper check against it is not ported).
fn car_id(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) & 0x7fff_ffff
}

/// The pedal pressure (Pa) at which a brake makes `torque` N·m: NGP's brake torque is `mu x pressure x piston area x
/// effective radius` (`engine_driveline::brake::brake_step`), `mu` the pad's friction at its working temperature
/// (`MidBrakeTempCOF_NGP`), the area and radius those of the front (LF) or rear (LB) wheel in `<surface>.lsp`, else
/// `common.lsp`.
fn brake_pressure(pack: &Pack, surface: &str, front: bool, torque: f64) -> Result<f64, String> {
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

fn apply(car: &AcCar, pack: &mut Pack, gear_count_free: bool) -> Result<(), String> {
    let gears = car.gears.len();
    let (rpm, shape, peak) = torque_table(car);
    let steer_turns = car.steer_lock_deg.map(|d| d / 360.0);
    if steer_turns.is_none() {
        pack.report.notes.push("no CONTROLS/STEER_LOCK in car.ini: the baseline's steering lock stays".into());
    }
    let inv_mass = 1.0 / car.mass;
    let inertia = inverse_inertia(car.mass, car.inertia);
    let cg_y = -(car.wheelbase * car.front_weight);
    let radius = car.tyre_front.radius;

    // The donor's own layout must be the car's: same drive, and a donor the same gear count; a baseline's gear rows are
    // laid out for the car (`gears`).
    let mut donor_wheelbase = 0.0;
    pack.edit("r_tarmac.lsp", |e| {
        let layout = nibble(e.get_f64(&[], "Features_NGP")?);
        let want = match car.drive {
            Drive::Fwd => 4..=4,
            Drive::Rwd => 5..=5,
            Drive::Awd => 6..=7,
        };
        if !want.contains(&layout) {
            return Err(format!(
                "the baseline's drive layout (Features_NGP {layout}) is not the car's ({:?})",
                car.drive
            ));
        }
        if !gear_count_free {
            let donor_gears = e.get_f64(&["DriveOptions"], "Gears")? as usize;
            if donor_gears != gears + 2 {
                return Err(format!(
                    "the donor has {donor_gears} gear slots (reverse, neutral and {} gears), the car {gears} gears",
                    donor_gears - 2
                ));
            }
        }
        Ok(())
    })?;
    pack.edit("tarmac.lsp", |e| {
        let (front, rear) = (
            e.vec3(&["CAR_WHEEL_LF"], "vecDriveAxleJointPos_VF")?,
            e.vec3(&["CAR_WHEEL_LB"], "vecDriveAxleJointPos_VF")?,
        );
        donor_wheelbase = rear[1] - front[1];
        Ok(())
    })?;
    let dy = -(car.wheelbase - donor_wheelbase);
    pack.report.notes.push(format!(
        "wheelbase {:.3} m (baseline {:.3}): the front axle moves {dy:+.3} m in y",
        car.wheelbase, donor_wheelbase
    ));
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
    let drag = car.drag_area;
    // Per wheel: AC's `MAX_TORQUE` is the car's, `FRONT_SHARE` the front axle's part of it; the handbrake torque is the
    // rear axle's.
    let (front_t, rear_t) =
        (car.brake_torque * car.brake_front_share / 2.0, car.brake_torque * (1.0 - car.brake_front_share) / 2.0);
    let handbrake_pressure = if car.handbrake_torque > 0.0 {
        Some(brake_pressure(pack, "tarmac", false, car.handbrake_torque / 2.0)?)
    } else {
        None
    };

    for (name, ax) in [("front", &car.front), ("rear", &car.rear)] {
        if ax.spring_rate.is_none() || ax.damp_bump.is_none() || ax.damp_rebound.is_none() {
            pack.report.notes.push(format!(
                "{name} {} axle gives no wheel rate or damping the conversion can use (a corner spring on a lever, or a damper table): the baseline's stay",
                ax.type_name
            ));
        }
    }
    // The suspension from AC's points. An axle the generator refuses (a live axle, a linkage with no strut equivalent)
    // keeps the baseline's, with a note.
    let hub_offset =
        pack.lsp("tarmac.lsp")?.get(&["CAR_WHEEL_LF", "Tyre"], "HubOffset_NGP")?.trim().parse().unwrap_or(-0.045);
    let params = Params { hub_offset, ..Params::default() };
    let mut axles: [Option<[WheelGeometry; 2]>; 2] = [None, None];
    for (i, name) in ["front", "rear"].into_iter().enumerate() {
        // The two wheels of an axle are mirrors in the packs; AC's data that fits to two different wheels (a live axle
        // tagged as wishbones) or to an axle turned far out of the corpus' range is not a linkage NGP can hold.
        let sane = |g: [WheelGeometry; 2]| {
            let [l, r] = &g;
            let (a, b) = (l.wheel_axis_inclination, r.wheel_axis_inclination);
            if (a - b).abs() > 0.05 || a.abs().max(b.abs()) > 0.4 {
                Err(format!("the wheels' axle inclinations ({a:+.3}, {b:+.3} rad) are not a mirrored pair in range"))
            } else {
                Ok(g)
            }
        };
        match axle_geometry(car, i == 1, &params).and_then(sane) {
            Ok(g) => axles[i] = Some(g),
            Err(e) => pack.report.notes.push(format!("{name} suspension kept from the baseline: {e}")),
        }
    }
    // An axle kept from the baseline is rested at the default strut travel: the axle inclination that gives AC's static camber there; the spring's free length is then set for AC's load and
    // rate. `(travel, inclination, wheel rise per travel)` per wheel.
    let mut kept: [Option<(f64, f64, f64)>; 4] = [None; 4];
    if axles.iter().any(Option::is_none) {
        let (tarmac, setup, opts) =
            (pack.lsp("tarmac.lsp")?, pack.lsp("setups/d_tarmac.lsp")?, pack.lsp("r_tarmac.lsp")?);
        // The left wheel's pose stands for the axle (the baseline's wheels are mirrors).
        for (i, (_, _, _, front)) in WHEELS.into_iter().enumerate().step_by(2) {
            let axle = usize::from(!front);
            if axles[axle].is_some() {
                continue;
            }
            let name = ["front", "rear"][axle];
            let solved = (|| -> Result<(f64, f64, f64), String> {
                let mut g = from_pack(&tarmac, &setup, &opts, i)?;
                let t = params.static_travel;
                let target = if front { car.front.static_camber_deg } else { car.rear.static_camber_deg };
                let mut a = g.wheel_axis_inclination;
                for _ in 0..6 {
                    g.wheel_axis_inclination = a;
                    a -= (target - pose(&g, t, 0.0).camber_deg()).to_radians();
                }
                g.wheel_axis_inclination = a;
                if (pose(&g, t, 0.0).camber_deg() - target).abs() > 0.05 || (a - g.wheel_axis_inclination).abs() > 1.0 {
                    return Err("the camber does not settle on the baseline's linkage".into());
                }
                let dz = (pose(&g, t + 1e-4, 0.0).wheel_centre[2] - pose(&g, t - 1e-4, 0.0).wheel_centre[2]) / 2e-4;
                Ok((t, a, dz))
            })();
            match solved {
                Ok(k) => (kept[i], kept[i + 1]) = (Some(k), Some(k)),
                Err(e) => pack
                    .report
                    .notes
                    .push(format!("{name} springs and camber left as the baseline's (no rest pose to rebuild: {e})")),
            }
        }
    }
    // Wheel angle per metre of rack (left wheel) sets the rack's travel per turn: the lock's wheel angle over the gain.
    let rack_ratio = axles[0].as_ref().zip(car.steer_ratio).map(|([l, _], ratio)| {
        let gain = steering_gain(l);
        -gain.signum() * 360.0 / (ratio.abs() * gain.abs())
    });
    if let Some(r) = rack_ratio {
        pack.report.notes.push(format!("SteeringRackRatio {r:+.4} from the front linkage's steering gain"));
    }

    pack.edit("common.lsp", |e| {
        e.set(&["CAR_BODY"], "vecCenterOfGravity", &{
            let [x, _, z] = e.vec3(&["CAR_BODY"], "vecCenterOfGravity")?;
            format!("{} {} {}", n(x), n(cg_y), n(z))
        })?;
        e.num(&["CAR_ROOT"], "InverseMass", inv_mass)?;
        e.set(&["CAR_ROOT"], "vecLocalInverseInertiaDiagonal", &inertia.map(n).join(" "))?;
        e.num(&["CAR_ROOT"], "EffWheelRadius", radius)?;
        if let Some(t) = steer_turns {
            e.num(&["CAR_ROOT"], "MaxSteeringLock", t)?;
        }
        if let Some(r) = rack_ratio {
            e.num(&["CAR_ROOT"], "SteeringRackRatio", r)?;
        }
        if drag > 0.0 {
            let area = e.get_f64(&["CAR_ROOT"], "FrontArea")?;
            e.num(&["CAR_ROOT"], "DragCoefficient", drag / area)?;
        }
        // Downforce: NGP's two forces are the car's at 150 km/h (`car::aero_downforce`).
        if let Some([front, rear]) = car.downforce {
            e.set_if(&["CAR_ROOT"], "FrontDownforce_NGP", front.round())?;
            e.set_if(&["CAR_ROOT"], "RearDownforce_NGP", rear.round())?;
        }
        for k in 0..KNOTS {
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_RPM_NGP"), rpm[k])?;
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_NGP"), shape[k])?;
        }
        let donor_limit = e.get_f64(&["CAR_ROOT", "ControlUnit"], "RPMLimit")?;
        e.num(&["CAR_ROOT", "ControlUnit"], "RPMLimit", car.limiter)?;
        write_shift_tables(e, gears, car.limiter / donor_limit)?;
        e.num(&["CAR_ROOT", "Drive"], "EngineInertia", car.engine_inertia)?;
        if let Some(p) = handbrake_pressure {
            e.num(&["CAR_ROOT", "Drive"], "MaxHandbrakePressure", p.round())?;
        }
        Ok(())
    })?;

    for s in SURFACES {
        let (pf, pr) = (brake_pressure(pack, s, true, front_t)?, brake_pressure(pack, s, false, rear_t)?);
        pack.edit(&format!("{s}.lsp"), |e| {
            if e.lsp.has_block(&["CAR_BODY"]) {
                let [x, _, z] = e.vec3(&["CAR_BODY"], "vecCenterOfGravity")?;
                e.set(&["CAR_BODY"], "vecCenterOfGravity", &format!("{} {} {}", n(x), n(cg_y), n(z)))?;
            }
            if e.lsp.get(&["CAR_ROOT"], "CarId").is_ok() {
                e.set(&["CAR_ROOT"], "CarId", &car_id(&car.name).to_string())?;
            }
            for (i, (wheel, _, _, front)) in WHEELS.into_iter().enumerate() {
                let ax = if front { &car.front } else { &car.rear };
                let tyre = if front { &car.tyre_front } else { &car.tyre_rear };
                e.num(&[wheel], "InverseMass", 1.0 / ax.hub_mass)?;
                if let Some(pair) = &axles[usize::from(!front)] {
                    let g = &pair[i % 2];
                    let p = [wheel];
                    e.set(&p, "vecPosOffset_NGP", "0 0 0")?;
                    e.set(&p, "vecDriveAxleJointPos_VF", &v3(g.drive_axle_joint_pos))?;
                    e.num(&p, "WishboneLength", g.wishbone_length)?;
                    e.set(&p, "vecJointMount_VF", &v3(g.joint_mount))?;
                    e.set(&p, "vecJointAxis_VF", &v3(g.joint_axis))?;
                    e.set(&p, "vecSteeringMount_VF", &v3(g.steering_mount))?;
                    e.set(&p, "vecStrutRodMount_SF", &v3(g.strut_rod_mount))?;
                    e.set(&p, "vecStrutHubPoint_SF", &v3(g.strut_hub_point))?;
                    e.num(&p, "StrutDimX", g.strut_dim_x)?;
                    e.num(&p, "StrutDimZ", g.strut_dim_z)?;
                    e.set(&p, "WishboneSign", &format!("{:+}", g.wishbone_sign))?;
                    e.set(&p, "SteeringSign", &format!("{:+}", g.steering_sign))?;
                } else if front {
                    for key in ["vecDriveAxleJointPos_VF", "vecJointMount_VF", "vecSteeringMount_VF"] {
                        e.shift_y(&[wheel], key, dy)?;
                    }
                }
                let old_r = e.get_f64(&[wheel, "Tyre"], "CarcassRadius_NGP")?;
                let side = e.get_f64(&[wheel, "Tyre"], "SideWallHeight_NGP")?;
                // The bump stop's rate (N/m) is the rubber's stiffness; NGP ramps it in over the rubber's gap.
                if ax.bump_stop_rate > 0.0 {
                    e.set_if(&[wheel, "SpringDamper"], "BumpRubberStiffness", ax.bump_stop_rate)?;
                }
                e.num(&[wheel, "Tyre"], "CarcassRadius_NGP", tyre.radius - 0.010)?;
                e.num(&[wheel, "Tyre"], "SideWallHeight_NGP", side + (tyre.radius - 0.010 - old_r))?;
                e.num(&[wheel, "Tyre"], "CarcassWidth_NGP", tyre.width - 0.007)?;
                e.num(&[wheel, "Tyre"], "TreadWidth_NGP", tyre.width - 0.025)?;
            }
            Ok(())
        })?;

        let kept_rods: [Option<f64>; 4] = {
            let setup = pack.lsp(&format!("setups/d_{s}.lsp"))?;
            std::array::from_fn(|i| {
                kept[i].and_then(|_| setup.get(&[WHEELS[i].1], "SteeringRodLength").ok()?.trim().parse().ok())
            })
        };
        // The baseline's final drive and drop gear slots, the setup's ids; the gears may push them up.
        let layout = {
            let setup = pack.lsp(&format!("setups/d_{s}.lsp"))?;
            let id = |key: &str| setup.get(&["Drive"], key)?.trim().parse::<u32>().map_err(|e| format!("{key}: {e}"));
            gears::layout(gears, id("FinalDriveId")?, id("DropGearId")?)?
        };
        if s == "tarmac" {
            pack.report.notes.push(format!(
                "{gears} gears in rows 3 to {}; final drive in slot {}, drop gear in slot {}{}",
                layout.rows,
                layout.final_id,
                layout.drop_id,
                if layout.moved { " (moved up behind the gears)" } else { "" }
            ));
        }
        pack.edit(&format!("r_{s}.lsp"), |e| {
            let [x, _, z] = e.vec3(&["CarOptions"], "vecCenterOfGravity")?;
            e.set(&["CarOptions"], "vecCenterOfGravity", &format!("{} {} {}", n(x), n(cg_y), n(z)))?;
            e.num(&["CarOptions"], "InverseMass", inv_mass)?;
            if let Some(t) = steer_turns {
                e.num(&["CarOptions"], "MaxSteeringLockRangeMax", t + 0.001)?;
                e.num(&["CarOptions"], "MaxSteeringLockRangeMin", t - 0.001)?;
            }
            for k in 0..20 {
                let rpm = k as f64 * 500.0;
                let t = if rpm <= car.limiter { car.wot_torque(rpm) } else { 0.0 };
                e.num(&["CarOptions"], &format!("Tq{:02}", k * 5), t.round())?;
            }
            // The pedal pressure's slider reaches 20 % over what the AC car's brakes need.
            for (key, need) in [("Front", pf), ("Rear", pr)] {
                let max = e.get_f64(&["DriveOptions"], &format!("{key}BrakePressureMax"))?;
                e.num(&["DriveOptions"], &format!("{key}BrakePressureMax"), max.max(need * 1.2).round())?;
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
                } else if let (Some((_, incl, _)), Some(rod)) = (kept[i], kept_rods[i]) {
                    // The physics holds the setup's values to these ranges.
                    e.num(&[option], "SteeringRodMin", rod - 0.01)?;
                    e.num(&[option], "SteeringRodMax", rod + 0.01)?;
                    e.num(&[option], "WheelAxisInclMin", incl - 0.15)?;
                    e.num(&[option], "WheelAxisInclMax", incl + 0.15)?;
                    if i < 2 {
                        // The front moved with the wheelbase: its top mounts move with the joints.
                        for k in 0..8 {
                            let key = format!("vecTopMount{k:02}");
                            if e.vec3(&[option], &key).is_ok() {
                                e.shift_y(&[option], &key, dy)?;
                            }
                        }
                    }
                }
            }
            // The setup's anti-roll bars and bump stops must lie in their option ranges.
            for (axle, ax) in [("Front", &car.front), ("Rear", &car.rear)] {
                if let Some(rate) = ax.arb {
                    e.widen(&["CarOptions"], &format!("{axle}RollBarStiffness"), "", rate)?;
                }
                if ax.bump_stop_rate > 0.0 {
                    e.widen(&["DriveOptions"], "BumpStopStiffness", "_NGP", ax.bump_stop_rate)?;
                }
            }
            e.num(&["EngineOptions"], "MaxTorque_NGP", (peak * torque_scale).round())?;
            e.num(&["EngineOptions"], "IdleRPM_NGP", car.idle)?;
            let ratios: Vec<f64> = std::iter::once(car.reverse).chain(car.gears.iter().copied()).collect();
            write_gear_rows(e, &ratios, car.final_drive, &layout)?;
            Ok(())
        })?;

        pack.edit(&format!("setups/d_{s}.lsp"), |e| {
            write_gear_ids(e, &layout)?;
            if let Some(t) = steer_turns {
                e.num(&["Car"], "MaxSteeringLock", t)?;
            }
            // Differentials: an axle's lock under power and coast is `<Axle>DiffThrottle_00` and `Brake_00` (the other
            // knots are 0); the centre diff is an 11-knot map in the throttle and in the brake, which keeps its shape
            // and takes AC's lock as its top. Unverified against handling.
            let lock = |label: &str| car.diffs.iter().find(|(l, _)| l == label).map(|(_, d)| d);
            let (front, rear, centre) = match car.drive {
                Drive::Fwd => (lock("axle"), None, None),
                Drive::Rwd => (None, lock("axle"), None),
                Drive::Awd => (lock("front"), lock("rear"), lock("centre")),
            };
            for (axle, d) in [("Front", front), ("Rear", rear)] {
                if let Some(d) = d {
                    e.num(&["VehicleControlUnit"], &format!("{axle}DiffThrottle_00"), d.power)?;
                    e.num(&["VehicleControlUnit"], &format!("{axle}DiffBrake_00"), d.coast)?;
                }
            }
            if let Some(d) = centre {
                let (power, coast) = centre_locks(d, peak);
                for (prefix, lock) in [("CenterDiffThrottle", power), ("CenterDiffBrake", coast)] {
                    let top = (0..=10)
                        .filter_map(|k| e.get_f64(&["VehicleControlUnit"], &format!("{prefix}_{k:02}")).ok())
                        .fold(0.0, f64::max);
                    if top > 0.0 {
                        for k in 0..=10 {
                            let v = e.get_f64(&["VehicleControlUnit"], &format!("{prefix}_{k:02}"))?;
                            e.num(
                                &["VehicleControlUnit"],
                                &format!("{prefix}_{k:02}"),
                                (v / top * lock).clamp(0.0, 1.0),
                            )?;
                        }
                    } else {
                        // The baseline's centre diff has no lock to scale (most peers' centre diff is a fixed 50:50
                        // or a map the median zeroed): the lock goes in the first knot, which the types that read
                        // one value (locked, biasing, viscous) take. Left at 0 the diff is open and the slipping
                        // axle takes the torque.
                        e.num(&["VehicleControlUnit"], &format!("{prefix}_00"), lock)?;
                    }
                }
            }
            write_dynamics(e, &car.front, &car.rear)?;
            e.num(&["Drive"], "MaxBrakePressureFront", pf.round())?;
            e.num(&["Drive"], "MaxBrakePressureRear", pr.round())?;
            for (i, (_, setup, damper, front)) in WHEELS.into_iter().enumerate() {
                let ax = if front { &car.front } else { &car.rear };
                let spring = match ax.spring_rate {
                    Some(rate) => rate,
                    None => e.get_f64(&[damper], "SpringStiffness")?,
                };
                if let Some(pair) = &axles[usize::from(!front)] {
                    let g = &pair[i % 2];
                    let share = if front { car.front_weight } else { 1.0 - car.front_weight };
                    let dz = (pose(g, g.static_travel + 1e-4, 0.0).wheel_centre[2]
                        - pose(g, g.static_travel - 1e-4, 0.0).wheel_centre[2])
                        / 2e-4;
                    let force = car.mass * 9.81 * share / 2.0 / -dz;
                    let helper_min = e.get_f64(&[damper], "HelperSpringMinLength")?;
                    e.num(&[damper], "SpringLength", spring_free_length(force, spring, g.static_travel, helper_min))?;
                    e.set(&[setup], "TopMountSlot", "0")?;
                    e.num(&[setup], "SteeringRodLength", g.steering_rod_length)?;
                    e.num(&[setup], "StrutPlatformHeight", g.strut_platform_height)?;
                    e.num(&[setup], "WheelAxisInclination", g.wheel_axis_inclination)?;
                } else if kept[i].is_none() {
                    continue;
                } else if let Some((travel, incl, dz)) = kept[i] {
                    let share = if front { car.front_weight } else { 1.0 - car.front_weight };
                    let force = car.mass * 9.81 * share / 2.0 / -dz;
                    let helper_min = e.get_f64(&[damper], "HelperSpringMinLength")?;
                    e.num(&[damper], "SpringLength", spring_free_length(force, spring, travel, helper_min))?;
                    e.num(&[setup], "WheelAxisInclination", incl)?;
                }
                e.num(&[damper], "SpringStiffness", spring)?;
                if let Some(d) = ax.damp_bump {
                    e.num(&[damper], "DampingBump", d)?;
                }
                if let Some(d) = ax.damp_rebound {
                    e.num(&[damper], "DampingRebound", d)?;
                }
            }
            Ok(())
        })?;
    }

    for (name, ax) in [("front", &car.front), ("rear", &car.rear)] {
        if ax.arb.is_none() {
            pack.report.notes.push(format!(
                "no [ARB] {} in suspensions.ini: the {name} roll bar stays the baseline's",
                name.to_uppercase()
            ));
        }
    }
    if car.downforce.is_none() {
        pack.report.notes.push("no aero.ini: the baseline's downforce stays".into());
    }
    if car.drive == Drive::Awd && !car.diffs.iter().any(|(l, _)| l == "centre") {
        pack.report.notes.push(
            "no [AWD] centre diff in drivetrain.ini (only [DIFFERENTIAL] or [AWD2]): the nearest peer's centre diff stays".into(),
        );
    }
    pack.report.notes.push("kept from the donor or baseline: thermal and wear data, bump stop travels and damping, clutch and shift times, engine braking, brake discs, tyre grip, lights, body parts".into());
    if car.turbo.is_some() {
        pack.report.notes.push(
            "turbo: the torque table carries AC's boost approximation; NGP's own turbo keys are the donor's".into(),
        );
    }
    Ok(())
}

/// `setups/d_<surface>.lsp`: the anti-roll bars (AC's N/m is NGP's unit: the force on the bar per metre of the two
/// sides' travel difference), the bump stops' rate (N/m) and the fast damping. NGP's high-speed damping takes over from the
/// slow above its break speed (m/s), as AC's does above `DAMP_FAST_*THRESHOLD`. Keys a pack does not have (the bump stop
/// and high-speed rebound keys are NGP 7's) are not added.
fn write_dynamics(e: &mut Edit, front: &Axle, rear: &Axle) -> Result<(), String> {
    for (axle, ax) in [("Front", front), ("Rear", rear)] {
        if let Some(rate) = ax.arb {
            e.num(&["Car"], &format!("{axle}RollBarStiffness"), rate)?;
        }
        if ax.bump_stop_rate > 0.0 {
            e.set_if(&["Drive"], &format!("BumpStopStiffness{axle}_NGP"), ax.bump_stop_rate)?;
        }
        if let Some((damping, threshold)) = ax.fast_rebound {
            e.set_if(&["Drive"], &format!("HighSpeedDampingRebound{axle}_NGP"), damping)?;
            e.set_if(&["Drive"], &format!("HighSpeedBreakRebound{axle}_NGP"), threshold)?;
        }
    }
    for (_, _, damper, front_wheel) in WHEELS {
        if let Some((damping, threshold)) = if front_wheel { front } else { rear }.fast_bump {
            e.set_if(&[damper], "DampingBumpHighSpeed", damping)?;
            e.set_if(&[damper], "BumpHighSpeedBreak", threshold)?;
        }
    }
    Ok(())
}

/// The centre diff's lock under power and under coast as NGP's 0 to 1 value. AC's clutch pack holds `preload +
/// lock x torque through it`, so the preload counts as a share of the engine's peak torque: Polo and DS3 WRC have
/// lock 0 and a 500 N·m preload, which is a locked diff, not an open one.
fn centre_locks(d: &Diff, peak_torque: f64) -> (f64, f64) {
    let share = if peak_torque > 0.0 { d.preload / peak_torque } else { 0.0 };
    ((d.power + share).clamp(0.0, 1.0), (d.coast + share).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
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
        let edit = |file: &str, t: String| Edit {
            lsp: Lsp::new(t),
            file: file.into(),
            changes: Vec::new(),
            writes: Vec::new(),
        };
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
    fn a_preloaded_centre_diff_is_not_open() {
        let (power, coast) = centre_locks(&Diff { power: 0.0, coast: 0.0, preload: 500.0 }, 400.0);
        assert_eq!((power, coast), (1.0, 1.0));
        let (power, coast) = centre_locks(&Diff { power: 0.9, coast: 0.45, preload: 10.0 }, 588.0);
        assert!((power - 0.917).abs() < 1e-3 && (coast - 0.467).abs() < 1e-3);
        assert_eq!(centre_locks(&Diff { power: 0.3, coast: 0.2, preload: 0.0 }, 0.0), (0.3, 0.2));
    }

    #[test]
    fn teeth_hit_the_ratio() {
        for r in [3.1, 2.4, 2.0, 1.7, 1.4, 3.7, 1.1, 2.7143] {
            let (p, g) = teeth(r);
            assert!((g as f64 / p as f64 - r).abs() / r < 0.01, "{r}: {g}/{p}");
        }
        assert_eq!(teeth(-3.0).1, -teeth(3.0).1);
    }

    #[test]
    fn inertia_of_the_r2_box_is_near_ngps() {
        // AC R2: 1130 kg, box 1.695 x 1.481 x 3.982; NGP's Fiesta R2: 0.000577, 0.00281, 0.000562.
        let [pitch, roll, yaw] = inverse_inertia(1130.0, [1.695, 1.481, 3.982]);
        assert!((pitch / 0.000577 - 1.0).abs() < 0.05);
        assert!((yaw / 0.000562 - 1.0).abs() < 0.1);
        assert!(roll > 0.0);
    }

    #[test]
    fn dynamics_map_roll_bars_bump_stops_and_fast_damping() {
        let ax = |arb, fast_bump, fast_rebound| Axle {
            bump_stop_rate: 250000.0,
            arb,
            fast_bump,
            fast_rebound,
            ..Default::default()
        };
        let front = ax(Some(12000.0), Some((2200.0, 0.05)), Some((4000.0, 0.06)));
        let rear = ax(None, None, None);
        let mut text = String::from("((\"S\"\n Car\n (\"Car\"\n  FrontRollBarStiffness 15000\n  RearRollBarStiffness 15500\n )\n Drive\n (\":-D\"\n  BumpStopStiffnessFront_NGP 168000\n  BumpStopStiffnessRear_NGP 172500\n  HighSpeedBreakReboundFront_NGP 0.3\n  HighSpeedDampingReboundFront_NGP 4960\n )\n");
        for d in ["SpringDamperLF", "SpringDamperRF", "SpringDamperLB", "SpringDamperRB"] {
            text += &format!(" {d}\n (\":-D\"\n  BumpHighSpeedBreak 0.3\n  DampingBumpHighSpeed 4130\n )\n");
        }
        text += "))\n";
        let mut e = Edit { lsp: Lsp::new(text), file: "d".into(), changes: Vec::new(), writes: Vec::new() };
        write_dynamics(&mut e, &front, &rear).unwrap();
        let get = |e: &Edit, p: &[&str], k: &str| e.get_f64(p, k).unwrap();
        assert_eq!(get(&e, &["Car"], "FrontRollBarStiffness"), 12000.0);
        assert_eq!(get(&e, &["Car"], "RearRollBarStiffness"), 15500.0, "no [ARB] REAR: the baseline's stays");
        assert_eq!(get(&e, &["Drive"], "BumpStopStiffnessFront_NGP"), 250000.0);
        assert_eq!(get(&e, &["Drive"], "HighSpeedDampingReboundFront_NGP"), 4000.0);
        assert_eq!(get(&e, &["Drive"], "HighSpeedBreakReboundFront_NGP"), 0.06);
        assert_eq!(get(&e, &["SpringDamperRF"], "DampingBumpHighSpeed"), 2200.0);
        assert_eq!(get(&e, &["SpringDamperRF"], "BumpHighSpeedBreak"), 0.05);
        assert_eq!(get(&e, &["SpringDamperLB"], "DampingBumpHighSpeed"), 4130.0);
        // A key the pack lacks is not added.
        assert!(e.lsp.get(&["Drive"], "HighSpeedDampingReboundRear_NGP").is_err());
    }
}
