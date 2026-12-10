//! The NGP adapter: a [`CarSpec`] (ReRBR's own description of a car) onto an NGP physics pack. A pack of an NGP car, the
//! reference, is copied and everything the spec defines is written over it; what the spec has no counterpart for
//! (thermal and wear data, the diff maps, the hinge geometry of an axle the spec does not record, the hinged body
//! parts, the brake pads, tyre grip) is the reference's: the NGP-only constants. The reference is the installed pack
//! nearest the spec by drive layout, mass and power ([`reference`]); a donor pack or the median of the nearest seven
//! (the launcher's path, `convert`) can stand in. Every change is listed in the [`Report`], old value and new, and every
//! key's source (`spec`, `derived` or `ngp-constant`) in its provenance.
use crate::gears;
use crate::geometry::{axle_geometry, from_pack, pose, spring_free_length, steering_gain, Params, WheelGeometry, V3};
use crate::lsp_patch::Lsp;
use crate::provenance::{self, Provenance, Writes};
use rbr_car_spec::{Axle, CarSpec, Diff, DiffPosition, Layout};
#[cfg(test)]
use rbr_car_spec::{FastDamping, SuspensionKind, Tyre};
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
/// NGP's reference speed for the downforce keys: 150 km/h, m/s.
const NGP_DOWNFORCE_SPEED: f64 = 41.666668;
/// NGP's `EngineMass_NGP` is the engine's thermal mass: 20.0 kg per litre of displacement in all 42 installed packs
/// (19.5 to 20.5), against the spec's physical engine mass (`derive::ENGINE_KG_PER_LITRE` per litre).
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

/// NGP's inverse inertia diagonal in its axes (`x` lateral, `y` forward, `z` up: pitch, roll, yaw) of the spec's
/// `[roll, pitch, yaw]` moments.
pub fn inverse_inertia([roll, pitch, yaw]: [f64; 3]) -> [f64; 3] {
    [1.0 / pitch, 1.0 / roll, 1.0 / yaw]
}

/// The 16 `(rpm, shape)` knots of NGP's torque table and the peak torque the shape is relative to: 14 knots from 0 to
/// the limiter, then the cut (0) just above it and far above it.
pub fn torque_table(spec: &CarSpec) -> ([f64; KNOTS], [f64; KNOTS], f64) {
    let e = &spec.engine;
    let (peak, _) = e.peak_torque();
    let mut rpm = [0.0; KNOTS];
    let mut shape = [0.0; KNOTS];
    for i in 0..14 {
        rpm[i] = (e.rev_limit_rpm * i as f64 / 13.0).round();
        shape[i] = e.torque_at(rpm[i]) / peak;
    }
    rpm[14] = e.rev_limit_rpm + 250.0;
    rpm[15] = e.rev_limit_rpm + 2375.0;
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
    /// `[front, rear]`: the axle's suspension geometry is the spec's hardpoints fitted to a strut (`geometry`),
    /// not the reference's kept linkage.
    pub fitted: [bool; 2],
    /// Per wheel `[LF, RF, LR, RR]`: a kept axle whose inclination was solved for the spec's static camber.
    pub camber_solved: [bool; 4],
}

struct Pack {
    files: BTreeMap<String, Vec<u8>>,
    report: Report,
    /// The keys `apply` wrote from the spec alone, for the provenance.
    writes: Writes,
    /// The keys it wrote with a value of the reference pack in the computation.
    ref_writes: Writes,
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
        Ok(Pack { files, report: Report::default(), writes: Vec::new(), ref_writes: Vec::new() })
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
        let mut e = Edit::new(self.lsp(file)?, file);
        edit(&mut e).map_err(|m| format!("{file}: {m}"))?;
        self.files.insert(file.to_owned(), e.lsp.text.into_bytes());
        self.report.changes.extend(e.changes);
        self.writes.extend(e.writes);
        self.ref_writes.extend(e.ref_writes);
        Ok(())
    }
}

struct Edit {
    lsp: Lsp,
    file: String,
    changes: Vec<(String, String, String, String)>,
    /// `(file, path, key)` of every key written from the spec alone.
    writes: Writes,
    /// The keys written with a value of the reference pack in the computation (`ngp-constant`).
    ref_writes: Writes,
    /// Whether `set` records the key as written from the spec: a `set_ref` call turns it off for itself.
    pure: bool,
}

impl Edit {
    fn new(lsp: Lsp, file: &str) -> Edit {
        Edit { lsp, file: file.to_owned(), changes: Vec::new(), writes: Vec::new(), ref_writes: Vec::new(), pure: true }
    }

    fn wrote(&mut self, path: &[&str], key: &str) {
        let entry = (self.file.clone(), path.iter().map(|p| (*p).to_owned()).collect(), key.to_owned());
        if self.pure {
            self.writes.push(entry);
        } else {
            self.ref_writes.push(entry);
        }
    }

    /// `set` of a value computed with a value of the reference pack in it: the key depends on the reference, so it is
    /// `ngp-constant` in the provenance, not `derived`.
    fn set_ref(&mut self, path: &[&str], key: &str, value: &str) -> Result<(), String> {
        self.pure = false;
        let r = self.set(path, key, value);
        self.pure = true;
        r
    }

    fn num_ref(&mut self, path: &[&str], key: &str, value: f64) -> Result<(), String> {
        self.set_ref(path, key, &n(value))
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
            // Written only when the reference's range does not hold the value: it depends on the reference.
            if value < lo {
                self.num_ref(path, &min, value)?;
            }
            if value > hi {
                self.num_ref(path, &max, value)?;
            }
        }
        Ok(())
    }

    /// Moves a vector's y by `dy` (a vector of the reference's, moved).
    fn shift_y(&mut self, path: &[&str], key: &str, dy: f64) -> Result<(), String> {
        let [x, y, z] = self.vec3(path, key)?;
        self.set_ref(path, key, &format!("{} {} {}", n(x), n(y + dy), n(z)))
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
        // The shift points are the reference's, scaled to the new limiter: NGP-only, not the spec's.
        e.pure = false;
        let up_done = if g >= 8 || u != 0.0 || old_up[g] != 0.0 {
            e.set_or_add(&unit, &format!("Gear{g}Upshift"), &n(u), &after)
        } else {
            Ok(())
        };
        e.pure = true;
        up_done?;
        if g >= 8 || d != 0.0 || old_down[g] != 0.0 {
            // After the row's upshift, which a baseline whose peers have no upshift there (a top gear) lacks.
            let upshift = format!("Gear{g}Upshift");
            let after = if e.lsp.get(&unit, &upshift).is_ok() { upshift } else { after };
            e.pure = false;
            let done = e.set_or_add(&unit, &format!("Gear{g}Downshift"), &n(d), &after);
            e.pure = true;
            done?;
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
    // The drop gear makes up what the reference's final-drive row leaves of AC's ratio: it depends on that row.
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
/// AC splits the engine torque by `FRONT_SHARE` whatever the centre diff's lock (the front shafts take
/// `2sΔ`, the rears `2(1-s)Δ`); NGP has no split on types 1 to 6 (the split factor is a fixed 50:50), and on
/// type 7 the drive term splits by `TorqueSplit_NGP` percent to the rear axle (`car_init::drive`, types 6 and 7
/// otherwise take the same init branches). So: the low nibble of `Features_NGP` becomes 7 (the diff-type nibbles
/// above it stay the reference's) and `TorqueSplit_NGP` is `100 x (1 - front_share)`, an integer percent as the
/// key is read. `None` (a two-wheel-drive car, an AWD2 car, or an AWD car with no `[AWD] FRONT_SHARE`) leaves
/// the reference's drivetrain type and split untouched.
fn write_torque_split(e: &mut Edit, front_share: Option<f64>) -> Result<(), String> {
    let Some(s) = front_share else { return Ok(()) };
    let features = e.get_f64(&["DriveOptions"], "Features_NGP")? as u32;
    // The reference word with its type nibble replaced: it depends on the reference, so it is not a spec write.
    e.num_ref(&["DriveOptions"], "Features_NGP", ((features & !0xF) | 7) as f64)?;
    let rear_pct = ((1.0 - s.clamp(0.0, 1.0)) * 100.0).round();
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

/// The installed pack nearest the spec: its drive layout and gear count (or the nearest count), then nearest in log mass
/// and log power (`synth::nearest`'s first). Every NGP-only constant of the pack comes from it.
pub fn reference<'a>(corpus: &'a [crate::corpus::Peer], spec: &CarSpec) -> Result<&'a crate::corpus::Peer, String> {
    let want = crate::synth::Want::from_spec(spec);
    crate::synth::nearest_to(corpus, &want, 1)?.into_iter().next().ok_or_else(|| "no installed NGP car".to_owned())
}

/// The spec as a pack on the reference chosen from `corpus` ([`reference`]), written to `out`.
pub fn adapt(spec: &CarSpec, corpus: &[crate::corpus::Peer], out: &Path) -> Result<Report, String> {
    let (files, report) = adapt_files(spec, corpus)?;
    for (name, bytes) in &files {
        let path = out.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("{}: {e}", path.display()))?;
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(report)
}

/// [`adapt`] without writing: the adapted pack's files by name and its [`Report`], for the caller that turns the
/// pack into a version 2 car (`spec::car_from_spec` imports it) instead of writing it.
pub fn adapt_files(
    spec: &CarSpec,
    corpus: &[crate::corpus::Peer],
) -> Result<(BTreeMap<String, Vec<u8>>, Report), String> {
    let r = reference(corpus, spec)?;
    let files = r.files.iter().map(|(name, block)| (name.clone(), block.text().into_bytes())).collect();
    let mut pack = Pack { files, report: Report::default(), writes: Vec::new(), ref_writes: Vec::new() };
    pack.report.notes.push(format!("reference pack: {} (nearest by drive layout, gear count, mass and power)", r.name));
    apply(spec, &mut pack, true)?;
    pack.report.provenance = provenance::classify(&pack.files, None, &pack.writes, &pack.ref_writes)?;
    Ok((pack.files, pack.report))
}

/// The spec onto a copy of the donor pack at `donor`, written to `out`.
pub fn from_donor(spec: &CarSpec, donor: &Path, out: &Path) -> Result<Report, String> {
    let mut pack = Pack::read(donor)?;
    apply(spec, &mut pack, false)?;
    pack.write(out)?;
    Ok(pack.report)
}

/// The spec onto a baseline made from the installed NGP cars nearest it (`synth`: the median of the nearest seven, the
/// launcher's path): no donor. `car`'s own values pick the peers, as before the spec existed.
pub fn from_median(
    spec: &CarSpec,
    want: &crate::synth::Want,
    corpus: &[crate::corpus::Peer],
    out: &Path,
) -> Result<Report, String> {
    let peers = crate::synth::nearest_to(corpus, want, crate::synth::NEAREST)?;
    let base = crate::synth::baseline_to(corpus, want)?;
    let mut pack = Pack { files: base.files, report: Report::default(), writes: Vec::new(), ref_writes: Vec::new() };
    pack.report.notes.push(format!(
        "baseline from the median of: {}",
        peers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
    ));
    apply(spec, &mut pack, true)?;
    pack.report.provenance = provenance::classify(&pack.files, Some(&base.sources), &pack.writes, &pack.ref_writes)?;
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

fn apply(spec: &CarSpec, pack: &mut Pack, gear_count_free: bool) -> Result<(), String> {
    let gears = spec.driveline.gear_ratios.len();
    let limiter = spec.engine.rev_limit_rpm;
    let (rpm, shape, peak) = torque_table(spec);
    let steer_turns = spec.steering.lock_deg.map(|d| d / 360.0);
    if steer_turns.is_none() {
        pack.report.notes.push("no CONTROLS/STEER_LOCK in car.ini: the baseline's steering lock stays".into());
    }
    let mass = spec.body.mass;
    let wheelbase = spec.body.wheelbase;
    let front_weight = spec.body.cg_x / wheelbase;
    let inv_mass = 1.0 / mass;
    let inertia = inverse_inertia(spec.body.inertia);
    // NGP's `y` runs forward negative from the rear axle.
    let cg_y = -spec.body.cg_x;
    let radius = spec.front.tyre.radius;

    // The donor's own layout must be the car's: same drive, and a donor the same gear count; a baseline's gear rows are
    // laid out for the car (`gears`).
    let mut donor_wheelbase = 0.0;
    pack.edit("r_tarmac.lsp", |e| {
        let layout = nibble(e.get_f64(&[], "Features_NGP")?);
        let want = match spec.driveline.layout {
            Layout::Fwd => 4..=4,
            Layout::Rwd => 5..=5,
            Layout::Awd => 6..=7,
        };
        if !want.contains(&layout) {
            return Err(format!(
                "the baseline's drive layout (Features_NGP {layout}) is not the car's ({:?})",
                spec.driveline.layout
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
    let dy = -(wheelbase - donor_wheelbase);
    pack.report.notes.push(format!(
        "wheelbase {wheelbase:.3} m (baseline {donor_wheelbase:.3}): the front axle moves {dy:+.3} m in y"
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
    let drag = spec.body.drag_area;
    // Per wheel: the spec's brake torque is the car's, the front share the front axle's part of it; the handbrake
    // torque is the rear axle's.
    let brakes = &spec.brakes;
    let (front_t, rear_t) =
        (brakes.max_torque * brakes.front_share / 2.0, brakes.max_torque * (1.0 - brakes.front_share) / 2.0);
    let handbrake_torque = brakes.handbrake_torque;

    for (name, ax) in [("front", &spec.front), ("rear", &spec.rear)] {
        if ax.spring_rate.is_none() || ax.bump_damping.is_none() || ax.rebound_damping.is_none() {
            pack.report.notes.push(format!(
                "{name} {} axle gives no wheel rate or damping the conversion can use (a corner spring on a lever, or a damper table): the baseline's stay",
                ax.kind_name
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
        match axle_geometry(spec, i == 1, &params).and_then(sane) {
            Ok(g) => {
                axles[i] = Some(g);
                pack.report.fitted[i] = true;
            }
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
                let target = if front { spec.front.static_camber_deg } else { spec.rear.static_camber_deg };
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
    // Wheel angle per metre of rack (left wheel) sets the rack's travel per turn: the lock's wheel angle over the gain.
    let rack_ratio = axles[0].as_ref().zip(spec.steering.ratio).map(|([l, _], ratio)| {
        let gain = steering_gain(l);
        -gain.signum() * 360.0 / (ratio.abs() * gain.abs())
    });
    if let Some(r) = rack_ratio {
        pack.report.notes.push(format!("SteeringRackRatio {r:+.4} from the front linkage's steering gain"));
    }

    // The discs (spec or reference's): the brake pressures below are solved with their radius.
    let discs = brakes.disc_radius.zip(brakes.disc_mass);
    if discs.is_none() {
        pack.report.notes.push("no brake discs in the spec: the reference's discs stay".into());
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
    let handbrake_pressure = if handbrake_torque > 0.0 {
        Some(brake_pressure(pack, "tarmac", false, handbrake_torque / 2.0)?)
    } else {
        None
    };

    pack.edit("common.lsp", |e| {
        e.set_ref(&["CAR_BODY"], "vecCenterOfGravity", &{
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
        // The frontal area, m² (NGP's `FrontArea`) where the spec has it, else the reference's; `Cd = CdA / A`.
        match spec.body.frontal_area {
            Some(area) => {
                e.num(&["CAR_ROOT"], "FrontArea", area)?;
                if drag > 0.0 {
                    e.num(&["CAR_ROOT"], "DragCoefficient", drag / area)?;
                }
            }
            None if drag > 0.0 => {
                let area = e.get_f64(&["CAR_ROOT"], "FrontArea")?;
                e.num_ref(&["CAR_ROOT"], "DragCoefficient", drag / area)?;
            }
            None => {}
        }
        // Downforce: NGP's two forces are the car's at 150 km/h (`Downforce::reference_speed` scales to it by the
        // square of the speed).
        if let Some(d) = spec.aero.downforce {
            let scale = (NGP_DOWNFORCE_SPEED / d.reference_speed).powi(2);
            write_downforce(e, d.front * scale, d.rear * scale)?;
        }
        // The engine's size: NGP's `CylinderVolume_NGP` is a quarter of the displacement on every car, whatever its
        // cylinder count, and `EngineMass_NGP` its thermal mass, 20 kg per litre of displacement in every installed pack.
        if let Some(v) = spec.engine.displacement {
            e.set_if(&["CAR_ROOT", "Engine"], "CylinderVolume_NGP", v / 4.0)?;
        }
        if let Some(m) = spec.engine.mass {
            e.set_if(&["CAR_ROOT", "Engine"], "EngineMass_NGP", m * ENGINE_THERMAL_SHARE)?;
        }
        for k in 0..KNOTS {
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_RPM_NGP"), rpm[k])?;
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_NGP"), shape[k])?;
        }
        let donor_limit = e.get_f64(&["CAR_ROOT", "ControlUnit"], "RPMLimit")?;
        e.num(&["CAR_ROOT", "ControlUnit"], "RPMLimit", limiter)?;
        write_shift_tables(e, gears, limiter / donor_limit)?;
        e.num(&["CAR_ROOT", "Drive"], "EngineInertia", spec.engine.inertia)?;
        if let Some(p) = handbrake_pressure {
            e.num_ref(&["CAR_ROOT", "Drive"], "MaxHandbrakePressure", p.round())?;
        }
        Ok(())
    })?;

    for s in SURFACES {
        let (pf, pr) = (brake_pressure(pack, s, true, front_t)?, brake_pressure(pack, s, false, rear_t)?);
        pack.edit(&format!("{s}.lsp"), |e| {
            if e.lsp.has_block(&["CAR_BODY"]) {
                let [x, _, z] = e.vec3(&["CAR_BODY"], "vecCenterOfGravity")?;
                e.set_ref(&["CAR_BODY"], "vecCenterOfGravity", &format!("{} {} {}", n(x), n(cg_y), n(z)))?;
            }
            if e.lsp.get(&["CAR_ROOT"], "CarId").is_ok() {
                e.set(&["CAR_ROOT"], "CarId", &car_id(&spec.name).to_string())?;
            }
            for (i, (wheel, _, _, front)) in WHEELS.into_iter().enumerate() {
                let ax = if front { &spec.front } else { &spec.rear };
                let tyre = &ax.tyre;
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
                    // The hub point carries the reference tyre's `HubOffset_NGP` (`Params::hub_offset`).
                    e.set_ref(&p, "vecStrutHubPoint_SF", &v3(g.strut_hub_point))?;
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
                if let Some(rate) = ax.bump_stop_rate {
                    e.set_if(&[wheel, "SpringDamper"], "BumpRubberStiffness", rate)?;
                }
                e.num(&[wheel, "Tyre"], "CarcassRadius_NGP", tyre.radius - 0.010)?;
                // The reference's sidewall, grown by what the carcass radius grows.
                e.num_ref(&[wheel, "Tyre"], "SideWallHeight_NGP", side + (tyre.radius - 0.010 - old_r))?;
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
            e.set_ref(&["CarOptions"], "vecCenterOfGravity", &format!("{} {} {}", n(x), n(cg_y), n(z)))?;
            e.num(&["CarOptions"], "InverseMass", inv_mass)?;
            if let Some(t) = steer_turns {
                e.num(&["CarOptions"], "MaxSteeringLockRangeMax", t + 0.001)?;
                e.num(&["CarOptions"], "MaxSteeringLockRangeMin", t - 0.001)?;
            }
            for k in 0..20 {
                let rpm = k as f64 * 500.0;
                let t = if rpm <= limiter { spec.engine.torque_at(rpm) } else { 0.0 };
                e.num(&["CarOptions"], &format!("Tq{:02}", k * 5), t.round())?;
            }
            // The pedal pressure's slider reaches 20 % over what the AC car's brakes need.
            for (key, need) in [("Front", pf), ("Rear", pr)] {
                let max = e.get_f64(&["DriveOptions"], &format!("{key}BrakePressureMax"))?;
                e.num_ref(&["DriveOptions"], &format!("{key}BrakePressureMax"), max.max(need * 1.2).round())?;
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
                    e.num_ref(&[option], "SteeringRodMin", rod - 0.01)?;
                    e.num_ref(&[option], "SteeringRodMax", rod + 0.01)?;
                    e.num_ref(&[option], "WheelAxisInclMin", incl - 0.15)?;
                    e.num_ref(&[option], "WheelAxisInclMax", incl + 0.15)?;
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
            for (axle, ax) in [("Front", &spec.front), ("Rear", &spec.rear)] {
                if let Some(rate) = ax.anti_roll_bar {
                    e.widen(&["CarOptions"], &format!("{axle}RollBarStiffness"), "", rate)?;
                }
                if let Some(rate) = ax.bump_stop_rate {
                    e.widen(&["DriveOptions"], "BumpStopStiffness", "_NGP", rate)?;
                }
            }
            // The table's peak is the spec's, NGP's `MaxTorque_NGP` carries the reference's ratio to it.
            e.num_ref(&["EngineOptions"], "MaxTorque_NGP", (peak * torque_scale).round())?;
            e.num(&["EngineOptions"], "IdleRPM_NGP", spec.engine.idle_rpm)?;
            let ratios: Vec<f64> = std::iter::once(spec.driveline.reverse_ratio)
                .chain(spec.driveline.gear_ratios.iter().copied())
                .collect();
            write_gear_rows(e, &ratios, spec.driveline.final_drive, &layout)?;
            // The fixed front share, on an AWD car that states one, as a type 7 split. An AWD2 car states
            // none (its `[AWD]` share is a placeholder the reader drops), so it keeps the reference's type.
            let front_share =
                (spec.driveline.layout == Layout::Awd).then_some(spec.driveline.awd_front_share).flatten();
            write_torque_split(e, front_share)?;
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
            let lock = |at: DiffPosition| spec.driveline.diffs.iter().find(|d| d.position == at);
            let (front, rear, centre) = match spec.driveline.layout {
                Layout::Fwd => (lock(DiffPosition::Axle), None, None),
                Layout::Rwd => (None, lock(DiffPosition::Axle), None),
                Layout::Awd => (lock(DiffPosition::Front), lock(DiffPosition::Rear), lock(DiffPosition::Centre)),
            };
            for (axle, d) in [("Front", front), ("Rear", rear)] {
                if let Some(d) = d {
                    e.num(&["VehicleControlUnit"], &format!("{axle}DiffThrottle_00"), d.power_lock)?;
                    e.num(&["VehicleControlUnit"], &format!("{axle}DiffBrake_00"), d.coast_lock)?;
                }
            }
            if let Some(d) = centre {
                let (power, coast) = centre_locks(d, peak);
                // The centre diff keeps the reference's map shape under the spec's lock: NGP-only.
                for (prefix, lock) in [("CenterDiffThrottle", power), ("CenterDiffBrake", coast)] {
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
                        // The baseline's centre diff has no lock to scale (most peers' centre diff is a fixed 50:50
                        // or a map the median zeroed): the lock goes in the first knot, which the types that read
                        // one value (locked, biasing, viscous) take. Left at 0 the diff is open and the slipping
                        // axle takes the torque.
                        e.num(&["VehicleControlUnit"], &format!("{prefix}_00"), lock)?;
                    }
                }
            }
            write_dynamics(e, &spec.front, &spec.rear)?;
            // The pedal pressure that makes the spec's torque with the reference's pad friction and piston area.
            e.num_ref(&["Drive"], "MaxBrakePressureFront", pf.round())?;
            e.num_ref(&["Drive"], "MaxBrakePressureRear", pr.round())?;
            for (i, (_, setup, damper, front)) in WHEELS.into_iter().enumerate() {
                let ax = if front { &spec.front } else { &spec.rear };
                let spring = match ax.spring_rate {
                    Some(rate) => rate,
                    None => e.get_f64(&[damper], "SpringStiffness")?,
                };
                if let Some(pair) = &axles[usize::from(!front)] {
                    let g = &pair[i % 2];
                    let share = if front { front_weight } else { 1.0 - front_weight };
                    let dz = (pose(g, g.static_travel + 1e-4, 0.0).wheel_centre[2]
                        - pose(g, g.static_travel - 1e-4, 0.0).wheel_centre[2])
                        / 2e-4;
                    let force = mass * 9.81 * share / 2.0 / -dz;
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
                } else if let Some((travel, incl, dz)) = kept[i] {
                    let share = if front { front_weight } else { 1.0 - front_weight };
                    let force = mass * 9.81 * share / 2.0 / -dz;
                    let helper_min = e.get_f64(&[damper], "HelperSpringMinLength")?;
                    // An axle kept from the reference: its linkage, so its inclination and spring length are NGP-only.
                    e.num_ref(&[damper], "SpringLength", spring_free_length(force, spring, travel, helper_min))?;
                    e.num_ref(&[setup], "WheelAxisInclination", incl)?;
                }
                e.num(&[damper], "SpringStiffness", spring)?;
                if let Some(d) = ax.bump_damping {
                    e.num(&[damper], "DampingBump", d)?;
                }
                if let Some(d) = ax.rebound_damping {
                    e.num(&[damper], "DampingRebound", d)?;
                }
            }
            Ok(())
        })?;
    }

    for (name, ax) in [("front", &spec.front), ("rear", &spec.rear)] {
        if ax.anti_roll_bar.is_none() {
            pack.report.notes.push(format!(
                "no [ARB] {} in suspensions.ini: the {name} roll bar stays the baseline's",
                name.to_uppercase()
            ));
        }
    }
    if spec.aero.downforce.is_none() {
        pack.report.notes.push("no aero.ini: the baseline's downforce stays".into());
    }
    if spec.driveline.layout == Layout::Awd && !spec.driveline.diffs.iter().any(|d| d.position == DiffPosition::Centre)
    {
        pack.report.notes.push(
            "no [AWD] centre diff in drivetrain.ini (only [DIFFERENTIAL] or [AWD2]): the nearest peer's centre diff stays".into(),
        );
    }
    pack.report.notes.push("kept from the reference: thermal and wear data, bump stop travels and damping, clutch and shift times, engine braking, brake pads and calipers, tyre grip, lights, body parts".into());
    Ok(())
}

/// `setups/d_<surface>.lsp`: the anti-roll bars (the spec's N/m is NGP's unit: the force on the bar per metre of the two
/// sides' travel difference), the bump stops' rate (N/m) and the fast damping. NGP's high-speed damping takes over from the
/// slow above its break speed (m/s), as AC's does above `DAMP_FAST_*THRESHOLD`. Keys a pack does not have (the bump stop
/// and high-speed rebound keys are NGP 7's) are not added.
fn write_dynamics(e: &mut Edit, front: &Axle, rear: &Axle) -> Result<(), String> {
    for (axle, ax) in [("Front", front), ("Rear", rear)] {
        if let Some(rate) = ax.anti_roll_bar {
            e.num(&["Car"], &format!("{axle}RollBarStiffness"), rate)?;
        }
        if let Some(rate) = ax.bump_stop_rate {
            e.set_if(&["Drive"], &format!("BumpStopStiffness{axle}_NGP"), rate)?;
        }
        if let Some(f) = ax.fast_rebound {
            e.set_if(&["Drive"], &format!("HighSpeedDampingRebound{axle}_NGP"), f.rate)?;
            e.set_if(&["Drive"], &format!("HighSpeedBreakRebound{axle}_NGP"), f.threshold)?;
        }
    }
    for (_, _, damper, front_wheel) in WHEELS {
        if let Some(f) = if front_wheel { front } else { rear }.fast_bump {
            e.set_if(&[damper], "DampingBumpHighSpeed", f.rate)?;
            e.set_if(&[damper], "BumpHighSpeedBreak", f.threshold)?;
        }
    }
    Ok(())
}

/// The centre diff's lock under power and under coast as NGP's 0 to 1 value. AC's clutch pack holds `preload +
/// lock x torque through it`, so the preload counts as a share of the engine's peak torque: Polo and DS3 WRC have
/// lock 0 and a 500 N·m preload, which is a locked diff, not an open one.
fn centre_locks(d: &Diff, peak_torque: f64) -> (f64, f64) {
    let share = if peak_torque > 0.0 { d.preload / peak_torque } else { 0.0 };
    ((d.power_lock + share).clamp(0.0, 1.0), (d.coast_lock + share).clamp(0.0, 1.0))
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
    fn a_front_share_becomes_a_type_7_torque_split() {
        // A type 6 pack (0x4436: centre locked, front and rear torque-biasing) with no TorqueSplit key.
        let mut e = Edit::new(
            Lsp::new("((\"x\"\n DriveOptions\n (\"(null)\"\n  Features_NGP 17462\n  Gears 7\n ))\n".into()),
            "r",
        );
        // No stated share: the reference's type and (absent) split stay.
        write_torque_split(&mut e, None).unwrap();
        assert_eq!(e.get_f64(&["DriveOptions"], "Features_NGP").unwrap(), 17462.0);
        assert!(e.lsp.get(&["DriveOptions"], "TorqueSplit_NGP").is_err());
        // 35 % to the front is a rear split of 65: type 7, the diff nibbles kept, the key added after Features.
        write_torque_split(&mut e, Some(0.35)).unwrap();
        let features = e.get_f64(&["DriveOptions"], "Features_NGP").unwrap() as u32;
        assert_eq!((features & 0xF, features & !0xF), (7, 17462 & !0xF));
        assert_eq!(e.get_f64(&["DriveOptions"], "TorqueSplit_NGP").unwrap(), 65.0);
        assert!(e.lsp.text.find("TorqueSplit_NGP").unwrap() < e.lsp.text.find("Gears").unwrap());
        // A stated 50 % is still type 7 with a 50 split (the type6 50:50 factor, written down).
        write_torque_split(&mut e, Some(0.5)).unwrap();
        assert_eq!(e.get_f64(&["DriveOptions"], "TorqueSplit_NGP").unwrap(), 50.0);
        // Out-of-range shares clamp to the axles.
        write_torque_split(&mut e, Some(1.4)).unwrap();
        assert_eq!(e.get_f64(&["DriveOptions"], "TorqueSplit_NGP").unwrap(), 0.0);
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

    fn diff(power_lock: f64, coast_lock: f64, preload: f64) -> Diff {
        Diff { position: DiffPosition::Centre, power_lock, coast_lock, preload }
    }

    #[test]
    fn a_preloaded_centre_diff_is_not_open() {
        let (power, coast) = centre_locks(&diff(0.0, 0.0, 500.0), 400.0);
        assert_eq!((power, coast), (1.0, 1.0));
        let (power, coast) = centre_locks(&diff(0.9, 0.45, 10.0), 588.0);
        assert!((power - 0.917).abs() < 1e-3 && (coast - 0.467).abs() < 1e-3);
        assert_eq!(centre_locks(&diff(0.3, 0.2, 0.0), 0.0), (0.3, 0.2));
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
    fn writes_with_a_reference_value_are_kept_apart() {
        let mut e = Edit::new(Lsp::new("((\"S\"\n Drive\n (\":-D\"\n  A 1\n  B 2\n  C 3\n )\n))\n".into()), "f");
        e.num(&["Drive"], "A", 5.0).unwrap();
        e.num_ref(&["Drive"], "B", 6.0).unwrap();
        assert_eq!((e.writes.len(), e.ref_writes.len()), (1, 1));
        let files = BTreeMap::from([("f".to_owned(), e.lsp.text.clone().into_bytes())]);
        let p = provenance::classify(&files, None, &e.writes, &e.ref_writes).unwrap();
        let of = |k: &str| {
            p.iter()
                .find(|e| e.path.ends_with(k))
                .map(|e| (e.source, e.computed))
                .unwrap_or_else(|| panic!("{k}: {p:?}"))
        };
        assert_eq!(of("A"), (provenance::Source::Spec, false));
        assert_eq!(of("B"), (provenance::Source::NgpConstant, true));
        assert_eq!(of("C"), (provenance::Source::NgpConstant, false));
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
        let stage = |rate, threshold| Some(FastDamping { rate, threshold });
        let ax = |anti_roll_bar, fast_bump, fast_rebound| Axle {
            kind: SuspensionKind::Strut,
            kind_name: "STRUT".into(),
            hardpoints: None,
            track: 1.5,
            spring_rate: None,
            bump_damping: None,
            rebound_damping: None,
            fast_bump,
            fast_rebound,
            anti_roll_bar,
            bump_stop_rate: Some(250000.0),
            static_camber_deg: 0.0,
            toe_out: 0.0,
            hub_mass: 30.0,
            tyre: Tyre { width: 0.2, radius: 0.3, rim_radius: 0.2 },
        };
        let front = ax(Some(12000.0), stage(2200.0, 0.05), stage(4000.0, 0.06));
        let rear = ax(None, None, None);
        let mut text = String::from("((\"S\"\n Car\n (\"Car\"\n  FrontRollBarStiffness 15000\n  RearRollBarStiffness 15500\n )\n Drive\n (\":-D\"\n  BumpStopStiffnessFront_NGP 168000\n  BumpStopStiffnessRear_NGP 172500\n  HighSpeedBreakReboundFront_NGP 0.3\n  HighSpeedDampingReboundFront_NGP 4960\n )\n");
        for d in ["SpringDamperLF", "SpringDamperRF", "SpringDamperLB", "SpringDamperRB"] {
            text += &format!(" {d}\n (\":-D\"\n  BumpHighSpeedBreak 0.3\n  DampingBumpHighSpeed 4130\n )\n");
        }
        text += "))\n";
        let mut e = Edit::new(Lsp::new(text), "d");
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
