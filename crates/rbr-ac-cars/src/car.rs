//! The values of a car's data files the conversion uses, typed. A missing required file or key is an error naming
//! it; optional ones (turbo, AWD diffs) are `None`.
use crate::source::CarData;
use crate::text::{lut, Ini};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuspensionKind {
    Strut,
    DoubleWishbone,
    /// `AXLE` (live axle), `ML` (multilink), `COSMIC` (rigid bodies and joints) or any other type: the linkage is not read
    /// (the arm points are zero), `Axle::type_name` names it. Track, hub mass, camber and toe are read; spring and
    /// damper where the file gives the wheel's own (see [`axle`]).
    Other,
}

/// One axle's suspension, points in AC's car frame (x left, y up, z forward; metres, from the axle's centre line
/// at the wheel's height: the file's own origin, see `notes`).
#[derive(Clone, Debug)]
pub struct Axle {
    pub kind: SuspensionKind,
    /// The file's `TYPE` in upper case.
    pub type_name: String,
    pub track: f64,
    pub hub_mass: f64,
    pub static_camber_deg: f64,
    pub toe_out: f64,
    /// The wheel rate (N/m); `None` where the file has only a corner spring whose lever ratio is not known.
    pub spring_rate: Option<f64>,
    pub bump_stop_rate: f64,
    /// Slow bump and rebound damping (N s/m); `None` as the spring.
    pub damp_bump: Option<f64>,
    pub damp_rebound: Option<f64>,
    pub strut_car: Option<[f64; 3]>,
    pub strut_tyre: Option<[f64; 3]>,
    pub arm_bottom_front: [f64; 3],
    pub arm_bottom_rear: [f64; 3],
    pub arm_bottom_tyre: [f64; 3],
    pub arm_top_front: Option<[f64; 3]>,
    pub arm_top_rear: Option<[f64; 3]>,
    pub arm_top_tyre: Option<[f64; 3]>,
    pub steer_car: [f64; 3],
    pub steer_tyre: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct Tyre {
    pub name: String,
    pub width: f64,
    pub radius: f64,
    pub rim_radius: f64,
}

#[derive(Clone, Debug)]
pub struct Turbo {
    pub max_boost: f64,
    pub reference_rpm: f64,
    pub gamma: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    Fwd,
    Rwd,
    Awd,
}

#[derive(Clone, Debug)]
pub struct Diff {
    pub power: f64,
    pub coast: f64,
    pub preload: f64,
}

#[derive(Clone, Debug)]
pub struct AcCar {
    pub name: String,
    pub mass: f64,
    pub inertia: [f64; 3],
    /// `None` where `car.ini` has no `[CONTROLS] STEER_LOCK`: the baseline's lock stays.
    pub steer_lock_deg: Option<f64>,
    pub steer_ratio: Option<f64>,
    pub wheelbase: f64,
    /// Share of the weight on the front axle.
    pub front_weight: f64,
    pub front: Axle,
    pub rear: Axle,
    /// Torque in N·m by rpm (AC's `power.lut`, whose name says power).
    pub torque: Vec<(f64, f64)>,
    pub limiter: f64,
    pub idle: f64,
    pub engine_inertia: f64,
    pub turbo: Option<Turbo>,
    pub drive: Drive,
    pub gears: Vec<f64>,
    pub reverse: f64,
    pub final_drive: f64,
    /// Front, centre, rear (AWD), or the single axle diff.
    pub diffs: Vec<(String, Diff)>,
    /// Front share of the drive torque in percent (AWD).
    pub awd_front_share: Option<f64>,
    /// The drag area (m²): each wing's `CD_GAIN × CD(0°) × chord × span`, summed.
    pub drag_area: f64,
    pub brake_torque: f64,
    /// The handbrake's torque on the rear axle (N·m).
    pub handbrake_torque: f64,
    pub brake_front_share: f64,
    pub tyre_front: Tyre,
    pub tyre_rear: Tyre,
}

fn need<T>(v: Option<T>, what: &str) -> Result<T, String> {
    v.ok_or_else(|| format!("missing {what}"))
}

/// A `COSMIC` axle's own spring or damper: the first `<AXLE>_COILOVER_0` / `<AXLE>_DAMPER_0` section that acts on the
/// hub or the live axle (a lever to a wishbone has an unknown ratio), as `(rate, bump, rebound)`.
fn cosmic_corner(ini: &Ini, s: &str) -> (Option<f64>, Option<f64>, Option<f64>) {
    let (mut rate, mut bump, mut rebound) = (None, None, None);
    for part in ["COILOVER_0", "DAMPER_0"] {
        let section = format!("{s}_{part}");
        let on_hub = ini
            .str(&section, "BODY_B")
            .is_some_and(|b| b.to_uppercase().starts_with("HUB") || b.eq_ignore_ascii_case("AXLE"));
        if on_hub {
            rate = rate.or(ini.f64(&section, "RATE"));
            bump = bump.or(ini.f64(&section, "DAMP_BUMP"));
            rebound = rebound.or(ini.f64(&section, "DAMP_REBOUND"));
        }
    }
    (rate, bump, rebound)
}

fn axle(ini: &Ini, s: &str) -> Result<Axle, String> {
    let f = |k: &str| need(ini.f64(s, k), &format!("{s}/{k}"));
    let v = |k: &str| need(ini.vec3(s, k), &format!("{s}/{k}"));
    let type_name = ini.str(s, "TYPE").map(|t| t.split_whitespace().next().unwrap_or("").to_uppercase());
    let kind = match type_name.as_deref() {
        Some("STRUT") => SuspensionKind::Strut,
        Some("DWB") => SuspensionKind::DoubleWishbone,
        Some(_) => SuspensionKind::Other,
        None => return Err(format!("missing {s}/TYPE")),
    };
    let strut = kind == SuspensionKind::Strut;
    let other = kind == SuspensionKind::Other;
    // The points only the linkage generator reads: zero for a type it does not take.
    let point = |k: &str| if other { Ok([0.0; 3]) } else { v(k) };
    let dwb = |k: &str| if strut || other { Ok(None) } else { v(k).map(Some) };
    let (spring_rate, damp_bump, damp_rebound) = if other && ini.f64(s, "SPRING_RATE").is_none() {
        cosmic_corner(ini, s)
    } else {
        (Some(f("SPRING_RATE")?), Some(f("DAMP_BUMP")?), Some(f("DAMP_REBOUND")?))
    };
    Ok(Axle {
        kind,
        type_name: type_name.unwrap_or_default(),
        track: f("TRACK")?,
        hub_mass: f("HUB_MASS")?,
        static_camber_deg: f("STATIC_CAMBER")?,
        toe_out: f("TOE_OUT")?,
        spring_rate,
        bump_stop_rate: ini.f64(s, "BUMP_STOP_RATE").unwrap_or(0.0),
        damp_bump,
        damp_rebound,
        strut_car: if strut { Some(v("STRUT_CAR")?) } else { None },
        strut_tyre: if strut { Some(v("STRUT_TYRE")?) } else { None },
        arm_bottom_front: point("WBCAR_BOTTOM_FRONT")?,
        arm_bottom_rear: point("WBCAR_BOTTOM_REAR")?,
        arm_bottom_tyre: point("WBTYRE_BOTTOM")?,
        arm_top_front: dwb("WBCAR_TOP_FRONT")?,
        arm_top_rear: dwb("WBCAR_TOP_REAR")?,
        arm_top_tyre: dwb("WBTYRE_TOP")?,
        steer_car: point("WBCAR_STEER")?,
        steer_tyre: point("WBTYRE_STEER")?,
    })
}

fn drag_area(data: &CarData) -> f64 {
    let Some(text) = data.text("aero.ini") else { return 0.0 };
    let aero = Ini::parse(&text);
    (0..)
        .map(|i| format!("WING_{i}"))
        .take_while(|s| aero.has_section(s))
        .map(|s| {
            let cd = aero
                .str(&s, "LUT_AOA_CD")
                .and_then(|f| data.text(f))
                .map_or(0.0, |t| crate::text::interp(&lut(&t), 0.0));
            aero.f64(&s, "CD_GAIN").unwrap_or(1.0)
                * cd
                * aero.f64(&s, "CHORD").unwrap_or(0.0)
                * aero.f64(&s, "SPAN").unwrap_or(0.0)
        })
        .sum()
}

/// The tyre of the car's first compound: `[FRONT]`/`[REAR]`.
fn tyre(ini: &Ini, s: &str) -> Result<Tyre, String> {
    Ok(Tyre {
        name: ini.str(s, "NAME").unwrap_or("").to_owned(),
        width: need(ini.f64(s, "WIDTH"), &format!("{s}/WIDTH"))?,
        radius: need(ini.f64(s, "RADIUS"), &format!("{s}/RADIUS"))?,
        rim_radius: need(ini.f64(s, "RIM_RADIUS"), &format!("{s}/RIM_RADIUS"))?,
    })
}

/// The diffs `drivetrain.ini` gives: an AWD car's front, centre and rear (`[AWD]`), else the axle's (`[DIFFERENTIAL]`).
/// An `AWD` car with no `[AWD]` diffs (Golf R) has only `[DIFFERENTIAL]`: that is what couples its axles, so it is the
/// centre diff. Left open, the baseline's median centre diff sends all the torque to the slipping front axle and the
/// car does not launch.
fn read_diffs(drv: &Ini, drive: Drive) -> Vec<(String, Diff)> {
    let diff = |s: &str, p: &str| {
        Some(Diff {
            power: drv.f64(s, &format!("{p}POWER"))?,
            coast: drv.f64(s, &format!("{p}COAST"))?,
            preload: drv.f64(s, &format!("{p}PRELOAD"))?,
        })
    };
    let mut diffs = Vec::new();
    if drive == Drive::Awd {
        for (label, prefix) in [("front", "FRONT_DIFF_"), ("centre", "CENTRE_DIFF_"), ("rear", "REAR_DIFF_")] {
            diffs.extend(diff("AWD", prefix).map(|d| (label.to_owned(), d)));
        }
        if diffs.is_empty() {
            diffs.extend(diff("DIFFERENTIAL", "").map(|d| ("centre".to_owned(), d)));
        }
    } else {
        diffs.extend(diff("DIFFERENTIAL", "").map(|d| ("axle".to_owned(), d)));
    }
    diffs
}

impl AcCar {
    pub fn read(name: &str, data: &CarData) -> Result<AcCar, String> {
        let ini = |file: &str| data.text(file).map(|t| Ini::parse(&t)).ok_or_else(|| format!("no {file}"));
        let (car, susp, eng, drv, brk, tyr) = (
            ini("car.ini")?,
            ini("suspensions.ini")?,
            ini("engine.ini")?,
            ini("drivetrain.ini")?,
            ini("brakes.ini")?,
            ini("tyres.ini")?,
        );
        let inertia = need(car.vec3("BASIC", "INERTIA"), "car.ini BASIC/INERTIA")?;
        let power_file = eng.str("HEADER", "POWER_CURVE").unwrap_or("power.lut").to_owned();
        let torque = lut(&need(data.text(&power_file), &power_file)?);
        let gears: Vec<f64> = (1..=need(drv.f64("GEARS", "COUNT"), "GEARS/COUNT")? as usize)
            .map(|i| need(drv.f64("GEARS", &format!("GEAR_{i}")), &format!("GEARS/GEAR_{i}")))
            .collect::<Result<_, _>>()?;
        let drive = match drv
            .str("TRACTION", "TYPE")
            .map(|t| t.split_whitespace().next().unwrap_or("").to_uppercase())
            .as_deref()
        {
            Some("FWD") => Drive::Fwd,
            Some("RWD") => Drive::Rwd,
            Some("AWD" | "AWD2") => Drive::Awd,
            other => return Err(format!("TRACTION/TYPE {other:?}")),
        };
        let diffs = read_diffs(&drv, drive);
        Ok(AcCar {
            name: name.to_owned(),
            mass: need(car.f64("BASIC", "TOTALMASS"), "car.ini BASIC/TOTALMASS")?,
            inertia,
            steer_lock_deg: car.f64("CONTROLS", "STEER_LOCK"),
            steer_ratio: car.f64("CONTROLS", "STEER_RATIO"),
            wheelbase: need(susp.f64("BASIC", "WHEELBASE"), "WHEELBASE")?,
            front_weight: need(susp.f64("BASIC", "CG_LOCATION"), "CG_LOCATION")?,
            front: axle(&susp, "FRONT")?,
            rear: axle(&susp, "REAR")?,
            torque,
            limiter: need(eng.f64("ENGINE_DATA", "LIMITER"), "LIMITER")?,
            idle: eng.f64("ENGINE_DATA", "MINIMUM").unwrap_or(1000.0),
            engine_inertia: need(eng.f64("ENGINE_DATA", "INERTIA"), "engine INERTIA")?,
            turbo: eng.has_section("TURBO_0").then(|| Turbo {
                max_boost: eng.f64("TURBO_0", "MAX_BOOST").unwrap_or(0.0),
                reference_rpm: eng.f64("TURBO_0", "REFERENCE_RPM").unwrap_or(0.0),
                gamma: eng.f64("TURBO_0", "GAMMA").unwrap_or(1.0),
            }),
            drive,
            gears,
            reverse: drv.f64("GEARS", "GEAR_R").unwrap_or(0.0),
            final_drive: need(drv.f64("GEARS", "FINAL"), "GEARS/FINAL")?,
            diffs,
            awd_front_share: drv.f64("AWD", "FRONT_SHARE"),
            drag_area: drag_area(data),
            handbrake_torque: brk.f64("DATA", "HANDBRAKE_TORQUE").unwrap_or(0.0),
            brake_torque: need(brk.f64("DATA", "MAX_TORQUE"), "brakes MAX_TORQUE")?,
            brake_front_share: need(brk.f64("DATA", "FRONT_SHARE"), "brakes FRONT_SHARE")?,
            tyre_front: tyre(&tyr, "FRONT")?,
            tyre_rear: tyre(&tyr, "REAR")?,
        })
    }

    /// Wide-open-throttle torque (N·m) at `rpm`: AC's `power.lut` times `1 + boost`. The boost builds as
    /// `MAX_BOOST × (rpm / REFERENCE_RPM)^GAMMA` up to `MAX_BOOST`. (An approximation: AC also lags it in time.)
    pub fn wot_torque(&self, rpm: f64) -> f64 {
        let base = crate::text::interp(&self.torque, rpm);
        match &self.turbo {
            Some(t) if t.reference_rpm > 0.0 => {
                base * (1.0 + (t.max_boost * (rpm / t.reference_rpm).powf(t.gamma)).min(t.max_boost))
            }
            _ => base,
        }
    }

    /// Peak torque in N·m and the rpm it is at.
    pub fn peak_torque(&self) -> (f64, f64) {
        self.torque
            .iter()
            .map(|&(rpm, _)| (self.wot_torque(rpm), rpm))
            .fold((0.0, 0.0), |b, c| if c.0 > b.0 { c } else { b })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_awd_car_with_only_a_differential_has_it_as_its_centre_diff() {
        let only = Ini::parse("[DIFFERENTIAL]\nPOWER=0.7\nCOAST=0.27\nPRELOAD=5\n");
        let d = read_diffs(&only, Drive::Awd);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].0.as_str(), d[0].1.power, d[0].1.preload), ("centre", 0.7, 5.0));
        let full = Ini::parse(
            "[DIFFERENTIAL]\nPOWER=0.5\nCOAST=0.3\nPRELOAD=1\n[AWD]\nFRONT_DIFF_POWER=0.1\nFRONT_DIFF_COAST=0.1\nFRONT_DIFF_PRELOAD=0\nCENTRE_DIFF_POWER=0.4\nCENTRE_DIFF_COAST=0.4\nCENTRE_DIFF_PRELOAD=2\nREAR_DIFF_POWER=0.2\nREAR_DIFF_COAST=0.2\nREAR_DIFF_PRELOAD=0\n",
        );
        let labels: Vec<_> = read_diffs(&full, Drive::Awd).into_iter().map(|(l, _)| l).collect();
        assert_eq!(labels, ["front", "centre", "rear"]);
        assert_eq!(read_diffs(&only, Drive::Rwd)[0].0, "axle");
    }
}
