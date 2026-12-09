//! An AC car onto an NGP physics pack, by donor: the pack of a hand-made NGP car of the same drive layout is copied and
//! the values AC defines directly are overwritten; everything AC has no counterpart for (thermal and wear data, the
//! diff maps, the hinge geometry, the hinged body parts, brake pressures, the roll bars) stays the donor's. Every
//! change is listed in the [`Report`], old value and new.
use crate::car::{AcCar, Diff, Drive};
use crate::geometry::{axle_geometry, from_pack, pose, spring_free_length, steering_gain, Params, WheelGeometry, V3};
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

fn v3(a: V3) -> String {
    a.map(n).join(" ")
}

fn nibble(features: f64) -> u32 {
    features as u32 & 0xF
}

/// Converts `car` onto a copy of the donor pack at `donor`, written to `out`.
pub fn convert(car: &AcCar, donor: &Path, out: &Path) -> Result<Report, String> {
    let mut pack = Pack::read(donor)?;
    apply(car, &mut pack)?;
    pack.write(out)?;
    Ok(pack.report)
}

/// Converts `car` onto a baseline made from the installed NGP cars nearest it (`synth`): no donor.
pub fn convert_synth(car: &AcCar, corpus: &[crate::corpus::Peer], out: &Path) -> Result<Report, String> {
    let peers = crate::synth::nearest(corpus, car, crate::synth::NEAREST)?;
    let mut pack = Pack { files: crate::synth::baseline(corpus, car)?, report: Report::default() };
    pack.report.notes.push(format!(
        "baseline from the median of: {}",
        peers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
    ));
    apply(car, &mut pack)?;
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

fn apply(car: &AcCar, pack: &mut Pack) -> Result<(), String> {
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
            return Err(format!(
                "the baseline's drive layout (Features_NGP {layout}) is not the car's ({:?})",
                car.drive
            ));
        }
        let donor_gears = e.get_f64(&["DriveOptions"], "Gears")? as usize;
        if donor_gears != gears + 2 {
            return Err(format!(
                "the baseline has {donor_gears} gear slots (reverse, neutral and {} gears), the car {gears} gears",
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
    let rack_ratio = axles[0].as_ref().map(|[l, _]| {
        let gain = steering_gain(l);
        -gain.signum() * 360.0 / (car.steer_ratio.abs() * gain.abs())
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
        e.num(&["CAR_ROOT"], "MaxSteeringLock", steer_turns)?;
        if let Some(r) = rack_ratio {
            e.num(&["CAR_ROOT"], "SteeringRackRatio", r)?;
        }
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
            e.num(&["Drive"], "MaxBrakePressureFront", pf.round())?;
            e.num(&["Drive"], "MaxBrakePressureRear", pr.round())?;
            for (i, (_, setup, damper, front)) in WHEELS.into_iter().enumerate() {
                let ax = if front { &car.front } else { &car.rear };
                if let Some(pair) = &axles[usize::from(!front)] {
                    let g = &pair[i % 2];
                    let share = if front { car.front_weight } else { 1.0 - car.front_weight };
                    let dz = (pose(g, g.static_travel + 1e-4, 0.0).wheel_centre[2]
                        - pose(g, g.static_travel - 1e-4, 0.0).wheel_centre[2])
                        / 2e-4;
                    let force = car.mass * 9.81 * share / 2.0 / -dz;
                    let helper_min = e.get_f64(&[damper], "HelperSpringMinLength")?;
                    e.num(
                        &[damper],
                        "SpringLength",
                        spring_free_length(force, ax.spring_rate, g.static_travel, helper_min),
                    )?;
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
                    e.num(&[damper], "SpringLength", spring_free_length(force, ax.spring_rate, travel, helper_min))?;
                    e.num(&[setup], "WheelAxisInclination", incl)?;
                }
                e.num(&[damper], "SpringStiffness", ax.spring_rate)?;
                e.num(&[damper], "DampingBump", ax.damp_bump)?;
                e.num(&[damper], "DampingRebound", ax.damp_rebound)?;
            }
            Ok(())
        })?;
    }

    pack.report.notes.push("kept from the donor or baseline: thermal and wear data, roll bars, bump stops, downforce, tyre grip, lights, body parts".into());
    if car.turbo.is_some() {
        pack.report.notes.push(
            "turbo: the torque table carries AC's boost approximation; NGP's own turbo keys are the donor's".into(),
        );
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
}
