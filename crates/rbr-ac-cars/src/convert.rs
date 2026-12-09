//! An AC car onto an NGP physics pack, by donor: the pack of a hand-made NGP car of the same drive layout is copied and
//! the values AC defines directly are overwritten; everything AC has no counterpart for (thermal and wear data, the
//! diff maps, the hinge geometry, the hinged body parts, brake pressures, the roll bars) stays the donor's. Every
//! change is listed in the [`Report`], old value and new.
use crate::car::{AcCar, Drive};
use crate::lsp_patch::Lsp;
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
}

struct Pack {
    files: BTreeMap<String, Vec<u8>>,
    report: Report,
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
        Ok(Pack { files, report: Report::default() })
    }

    fn lsp(&self, file: &str) -> Result<Lsp, String> {
        let b = self.files.get(file).ok_or_else(|| format!("the donor has no {file}"))?;
        Ok(Lsp::new(String::from_utf8_lossy(b).into_owned()))
    }

    /// Reads `file`, applies `edit`, stores it back.
    fn edit(&mut self, file: &str, edit: impl FnOnce(&mut Edit) -> Result<(), String>) -> Result<(), String> {
        let mut e = Edit { lsp: self.lsp(file)?, file: file.to_owned(), changes: Vec::new() };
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

    /// Moves a vector's y by `dy`.
    fn shift_y(&mut self, path: &[&str], key: &str, dy: f64) -> Result<(), String> {
        let [x, y, z] = self.vec3(path, key)?;
        self.set(path, key, &format!("{} {} {}", n(x), n(y + dy), n(z)))
    }
}

fn nibble(features: f64) -> u32 {
    features as u32 & 0xF
}

/// Converts `car` onto a copy of the donor pack at `donor`, written to `out`.
pub fn convert(car: &AcCar, donor: &Path, out: &Path) -> Result<Report, String> {
    let mut pack = Pack::read(donor)?;
    let gears = car.gears.len();
    let (rpm, shape, peak) = torque_table(car);
    let steer_turns = car.steer_lock_deg / 360.0;
    let inv_mass = 1.0 / car.mass;
    let inertia = inverse_inertia(car.mass, car.inertia);
    let cg_y = -(car.wheelbase * car.front_weight);
    let radius = car.tyre_front.radius;

    // The donor's own layout must be the car's: same drive, same gear count.
    let mut donor_wheelbase = 0.0;
    pack.edit("r_tarmac.lsp", |e| {
        let layout = nibble(e.get_f64(&[], "Features_NGP")?);
        let want = match car.drive {
            Drive::Fwd => 4..=4,
            Drive::Rwd => 5..=5,
            Drive::Awd => 6..=7,
        };
        if !want.contains(&layout) {
            return Err(format!("the donor's drive layout (Features_NGP {layout}) is not the car's ({:?})", car.drive));
        }
        let donor_gears = e.get_f64(&["DriveOptions"], "Gears")? as usize;
        if donor_gears != gears + 2 {
            return Err(format!(
                "the donor has {donor_gears} gear slots (reverse, neutral and {} gears), the car {gears} gears",
                donor_gears - 2
            ));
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
        "wheelbase {:.3} m (donor {:.3}): the front axle moves {dy:+.3} m in y",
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
        "peak torque {peak:.0} N·m at the crank, scaled by the donor's MaxTorque/table ratio {torque_scale:.3}"
    ));
    let drag = car.drag_area;

    pack.edit("common.lsp", |e| {
        e.set(&["CAR_BODY"], "vecCenterOfGravity", &{
            let [x, _, z] = e.vec3(&["CAR_BODY"], "vecCenterOfGravity")?;
            format!("{} {} {}", n(x), n(cg_y), n(z))
        })?;
        e.num(&["CAR_ROOT"], "InverseMass", inv_mass)?;
        e.set(&["CAR_ROOT"], "vecLocalInverseInertiaDiagonal", &inertia.map(n).join(" "))?;
        e.num(&["CAR_ROOT"], "EffWheelRadius", radius)?;
        e.num(&["CAR_ROOT"], "MaxSteeringLock", steer_turns)?;
        if drag > 0.0 {
            let area = e.get_f64(&["CAR_ROOT"], "FrontArea")?;
            e.num(&["CAR_ROOT"], "DragCoefficient", drag / area)?;
        }
        for k in 0..KNOTS {
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_RPM_NGP"), rpm[k])?;
            e.num(&["CAR_ROOT", "Engine"], &format!("Tq_{k:02}_NGP"), shape[k])?;
        }
        let donor_limit = e.get_f64(&["CAR_ROOT", "ControlUnit"], "RPMLimit")?;
        e.num(&["CAR_ROOT", "ControlUnit"], "RPMLimit", car.limiter)?;
        for g in 0..7 {
            for what in ["Upshift", "Downshift"] {
                let key = format!("Gear{g}{what}");
                let v = e.get_f64(&["CAR_ROOT", "ControlUnit"], &key)?;
                if v > 0.0 {
                    e.num(&["CAR_ROOT", "ControlUnit"], &key, (v * car.limiter / donor_limit).round())?;
                }
            }
        }
        e.num(&["CAR_ROOT", "Drive"], "EngineInertia", car.engine_inertia)?;
        Ok(())
    })?;

    for s in SURFACES {
        pack.edit(&format!("{s}.lsp"), |e| {
            if e.lsp.has_block(&["CAR_BODY"]) {
                let [x, _, z] = e.vec3(&["CAR_BODY"], "vecCenterOfGravity")?;
                e.set(&["CAR_BODY"], "vecCenterOfGravity", &format!("{} {} {}", n(x), n(cg_y), n(z)))?;
            }
            for (wheel, _, _, front) in WHEELS {
                let ax = if front { &car.front } else { &car.rear };
                let tyre = if front { &car.tyre_front } else { &car.tyre_rear };
                e.num(&[wheel], "InverseMass", 1.0 / ax.hub_mass)?;
                if front {
                    for key in ["vecDriveAxleJointPos_VF", "vecJointMount_VF", "vecSteeringMount_VF"] {
                        e.shift_y(&[wheel], key, dy)?;
                    }
                }
                let old_r = e.get_f64(&[wheel, "Tyre"], "CarcassRadius_NGP")?;
                let side = e.get_f64(&[wheel, "Tyre"], "SideWallHeight_NGP")?;
                e.num(&[wheel, "Tyre"], "CarcassRadius_NGP", tyre.radius - 0.010)?;
                e.num(&[wheel, "Tyre"], "SideWallHeight_NGP", side + (tyre.radius - 0.010 - old_r))?;
                e.num(&[wheel, "Tyre"], "CarcassWidth_NGP", tyre.width - 0.007)?;
                e.num(&[wheel, "Tyre"], "TreadWidth_NGP", tyre.width - 0.025)?;
            }
            Ok(())
        })?;

        pack.edit(&format!("r_{s}.lsp"), |e| {
            let [x, _, z] = e.vec3(&["CarOptions"], "vecCenterOfGravity")?;
            e.set(&["CarOptions"], "vecCenterOfGravity", &format!("{} {} {}", n(x), n(cg_y), n(z)))?;
            e.num(&["CarOptions"], "InverseMass", inv_mass)?;
            e.num(&["CarOptions"], "MaxSteeringLockRangeMax", steer_turns + 0.001)?;
            e.num(&["CarOptions"], "MaxSteeringLockRangeMin", steer_turns - 0.001)?;
            for k in 0..20 {
                let rpm = k as f64 * 500.0;
                let t = if rpm <= car.limiter { car.wot_torque(rpm) } else { 0.0 };
                e.num(&["CarOptions"], &format!("Tq{:02}", k * 5), t.round())?;
            }
            e.num(&["EngineOptions"], "MaxTorque_NGP", (peak * torque_scale).round())?;
            e.num(&["EngineOptions"], "IdleRPM_NGP", car.idle)?;
            for (i, ratio) in std::iter::once(car.reverse).chain(car.gears.iter().copied()).enumerate() {
                // Slot 1 reverse, slot 2 neutral, slots 3.. the gears.
                let slot = if i == 0 { 1 } else { i + 2 };
                let (p, g) = teeth(ratio);
                e.set(&["DriveOptions"], &format!("GearList{slot:02}Pinion"), &p.to_string())?;
                e.set(&["DriveOptions"], &format!("GearList{slot:02}Gear"), &g.to_string())?;
            }
            // The final drive is two slots in series: slot 9 (gear / pinion; 1:1 in some donors, a real ratio in others)
            // and the drop gear, slot 11 (pinion / gear, the donor's 53/12 is 4.4). Slot 9 stays; the drop gear makes
            // up the rest.
            let (p9, g9) =
                (e.get_f64(&["DriveOptions"], "GearList09Pinion")?, e.get_f64(&["DriveOptions"], "GearList09Gear")?);
            if p9 <= 0.0 || g9 <= 0.0 {
                return Err("the donor's final drive slot 9 is empty".into());
            }
            let (p, g) = teeth(car.final_drive / (g9 / p9));
            e.set(&["DriveOptions"], "GearList11Pinion", &g.to_string())?;
            e.set(&["DriveOptions"], "GearList11Gear", &p.to_string())?;
            Ok(())
        })?;

        pack.edit(&format!("setups/d_{s}.lsp"), |e| {
            e.num(&["Car"], "MaxSteeringLock", steer_turns)?;
            for (_, setup, damper, front) in WHEELS {
                let ax = if front { &car.front } else { &car.rear };
                e.num(&[setup], "WheelAxisInclination", ax.static_camber_deg.to_radians())?;
                e.num(&[damper], "SpringStiffness", ax.spring_rate)?;
                e.num(&[damper], "DampingBump", ax.damp_bump)?;
                e.num(&[damper], "DampingRebound", ax.damp_rebound)?;
            }
            Ok(())
        })?;
    }

    pack.report.notes.push("kept from the donor: thermal and wear data, brake pressures and discs, differentials, roll bars, hinge geometry (pivots, struts, steering), bump stops, downforce, tyre grip, lights, body parts".into());
    if car.turbo.is_some() {
        pack.report.notes.push(
            "turbo: the torque table carries AC's boost approximation; NGP's own turbo keys are the donor's".into(),
        );
    }
    for (name, bytes) in &pack.files {
        let path = out.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("{}: {e}", path.display()))?;
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(pack.report)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
